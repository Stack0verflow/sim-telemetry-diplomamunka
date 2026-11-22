use std::{future::Future, time::Duration};

use tauri::{AppHandle, Emitter};
use tokio::{sync::oneshot, time::MissedTickBehavior};

use crate::{
    structs::Session,
    telemetry::model::{
        ListenerTaskOutput, RecorderOutcome, RunningListener, SamplingRate, SessionRecorder,
        SourceFrame, TelemetryRuntime, TelemetrySource, TelemetrySourceDescriptor,
        TelemetrySourceError, TelemetrySourceErrorKind, SOURCE_CONNECTION_TIMEOUT,
        SOURCE_RETRY_INTERVAL,
    },
};

#[cfg(windows)]
use crate::telemetry::model::{WindowsTimerResolution, WINDOWS_TIMER_RESOLUTION_MS};

use super::source::{is_source_process_running, running_sources};

/**
 * Extension methods for the `SamplingRate` enum.
 */
impl SamplingRate {
    /**
     * Returns the interval duration corresponding to the sampling rate.
     */
    fn interval(self) -> Duration {
        match self {
            Self::Low => Duration::from_millis(25),
            Self::Medium => Duration::from_millis(10),
            Self::High => Duration::from_millis(5),
        }
    }

    #[cfg(windows)]
    /**
     * Returns `true` if the sampling rate requires a high-resolution timer on Windows.
     * This is relevant for ensuring accurate timing when using higher-frequency sampling rates.
     */
    fn requires_high_resolution_timer(self) -> bool {
        matches!(self, Self::Medium | Self::High)
    }
}

#[cfg(windows)]
/**
 * Extension methods for the `WindowsTimerResolution` struct.
 */
impl WindowsTimerResolution {
    /**
     * Requests the high-resolution timer for the Windows system.
     *
     * # Returns
     * `Ok(Self)` if successful, or an error code if the request fails.
     */
    fn request() -> Result<Self, u32> {
        // `timeBeginPeriod` sets the minimum timer resolution for the Windows system timer.
        let result =
            unsafe { windows_sys::Win32::Media::timeBeginPeriod(WINDOWS_TIMER_RESOLUTION_MS) };

        if result == windows_sys::Win32::Media::TIMERR_NOERROR {
            Ok(Self)
        } else {
            Err(result)
        }
    }
}

#[cfg(windows)]
/**
 * Extension methods for the `Drop` trait implementation of `WindowsTimerResolution`.
 */
impl Drop for WindowsTimerResolution {
    /**
     * Restores the Windows timer resolution when the `WindowsTimerResolution` instance is dropped.
     * This ensures that the system timer returns to its default resolution.
     */
    fn drop(&mut self) {
        let result =
            unsafe { windows_sys::Win32::Media::timeEndPeriod(WINDOWS_TIMER_RESOLUTION_MS) };
        if result != windows_sys::Win32::Media::TIMERR_NOERROR {
            tracing::error!(
                error = %result,
                "Failed to restore the Windows timer resolution"
            );
        }
    }
}

#[cfg(windows)]
/**
 * Requests a high-resolution timer for the given sampling rate on Windows, if required.
 *
 * # Returns
 * `Some(WindowsTimerResolution)` if a high-resolution timer was requested, or `None` if not required or the request failed.
 */
fn request_high_resolution_timer(sampling_rate: SamplingRate) -> Option<WindowsTimerResolution> {
    if !sampling_rate.requires_high_resolution_timer() {
        return None;
    }

    match WindowsTimerResolution::request() {
        Ok(guard) => Some(guard),
        Err(error) => {
            tracing::warn!(
                error = %error,
                "Failed to request {WINDOWS_TIMER_RESOLUTION_MS} ms Windows timer resolution, continuing with the system default"
            );
            None
        }
    }
}

impl TelemetryRuntime {
    /**
     * Starts a new telemetry session with the specified application handle, sampling rate, and session.
     *
     * # Returns
     * `Ok(())` if the session was successfully started, or an error message if a session is already running or if the operation fails.
     */
    pub fn start(
        &self,
        app_handle: AppHandle,
        sampling_rate: SamplingRate,
        session: Session,
    ) -> Result<(), String> {
        self.start_task(move |shutdown_receiver| async move {
            let task_app_handle = app_handle.clone();
            let output = run_listener(
                task_app_handle.clone(),
                sampling_rate,
                session,
                shutdown_receiver,
            )
            .await;

            if let Some(message) = output.error.as_ref() {
                tracing::error!("{message}");
                let _ = task_app_handle.emit("telemetry_connection_failed", message);
            }

            output
        })
    }

    /** Starts one listener task after atomically reserving the runtime slot. */
    fn start_task<F, Fut>(&self, task: F) -> Result<(), String>
    where
        F: FnOnce(oneshot::Receiver<()>) -> Fut + Send + 'static,
        Fut: Future<Output = ListenerTaskOutput> + Send + 'static,
    {
        let mut listener = self.listener.lock().map_err(|e| e.to_string())?;

        // if a telemetry session is already running, return an error
        if listener.is_some() {
            return Err("A telemetry session is already running".to_string());
        }

        // get the shutdown channel and its receiver for the listener task
        let (shutdown, shutdown_receiver) = oneshot::channel();
        let handle = tokio::spawn(task(shutdown_receiver));

        // store the running listener in the listener field
        *listener = Some(RunningListener {
            shutdown: Some(shutdown),
            handle,
        });

        Ok(())
    }

    /**
     * Stops the currently running telemetry session, if any.
     *
     * # Returns
     * `Some(ListenerTaskOutput)` if a session was running and has finished, `None` if no session was running, or an error message if the operation fails.
     */
    pub async fn stop(&self) -> Result<Option<ListenerTaskOutput>, String> {
        // lock the listener and take the running listener, if any
        let running_listener = self.listener.lock().map_err(|e| e.to_string())?.take();

        // if there was no running listener, return None
        let Some(mut running) = running_listener else {
            return Ok(None);
        };

        // send the shutdown signal to the listener task
        if let Some(shutdown) = running.shutdown.take() {
            let _ = shutdown.send(());
        }

        // wait for the listener task to finish and return its output
        join_listener(running).await.map(Some)
    }

    /**
     * Takes the final output of a finished telemetry listener task, if any.
     *
     * # Returns
     * `Some(ListenerTaskOutput)` if a finished listener task was available, `None` if no finished listener task was available,
     * or an error message if the operation fails.
     */
    pub async fn take_finished(&self) -> Result<Option<ListenerTaskOutput>, String> {
        let running_listener = {
            // lock the listener
            let mut listener = self.listener.lock().map_err(|e| e.to_string())?;

            // if the listener is finished then take it out of the runtime
            if listener
                .as_ref()
                .is_some_and(|running| running.handle.is_finished())
            {
                listener.take()
            } else {
                None
            }
        };

        // wait for the finished listener task, if any, and return its output
        match running_listener {
            Some(running) => join_listener(running).await.map(Some),
            None => Ok(None),
        }
    }
}

/** Minimal recorder surface used by the asynchronous runtime loop. */
trait RuntimeRecorder: Send {
    fn process(&mut self, frame: SourceFrame) -> Result<Option<crate::structs::Lap>, String>;
    fn finish(self: Box<Self>) -> RecorderOutcome;
}

impl RuntimeRecorder for SessionRecorder {
    fn process(&mut self, frame: SourceFrame) -> Result<Option<crate::structs::Lap>, String> {
        SessionRecorder::process(self, frame)
    }

    fn finish(self: Box<Self>) -> RecorderOutcome {
        SessionRecorder::finish(*self)
    }
}

struct ConnectedSource {
    descriptor: TelemetrySourceDescriptor,
    source: Box<dyn TelemetrySource>,
}

/** Performs one production source-discovery and connection attempt. */
fn discover_source() -> Result<Option<ConnectedSource>, TelemetrySourceError> {
    let matches = running_sources();
    if matches.len() > 1 {
        let games = matches
            .iter()
            .map(|source| source.game_abbreviation)
            .collect::<Vec<_>>()
            .join(", ");
        return Err(TelemetrySourceError::new(
            TelemetrySourceErrorKind::Fatal,
            format!("Multiple supported games are running ({games}). Close all but one and retry."),
        ));
    }

    let Some(descriptor) = matches.first().copied() else {
        return Ok(None);
    };

    match (descriptor.connect)() {
        Ok(source) => Ok(Some(ConnectedSource { descriptor, source })),
        Err(error) if error.kind == TelemetrySourceErrorKind::Fatal => Err(error),
        Err(_) => Ok(None),
    }
}

/**
 * Waits for a running telemetry listener task to finish and returns its output.
 *
 * # Arguments
 * * `running` - The running listener task to wait for.
 *
 * # Returns
 * `ListenerTaskOutput` if the task finishes successfully, or an error message if the task fails.
 */
async fn join_listener(running: RunningListener) -> Result<ListenerTaskOutput, String> {
    running
        .handle
        .await
        .map_err(|e| format!("Telemetry listener task failed: {e}"))
}

/**
 * Runs the telemetry listener task, handling connection to the telemetry source and shutdown signals.
 *
 * # Arguments
 * * `app_handle` - The application handle.
 * * `sampling_rate` - The target telemetry sampling rate.
 * * `session` - The telemetry session.
 * * `shutdown` - The shutdown signal receiver.
 *
 * # Returns
 * `ListenerTaskOutput` containing the result of the listener task.
 */
async fn run_listener(
    app_handle: AppHandle,
    sampling_rate: SamplingRate,
    session: Session,
    mut shutdown: oneshot::Receiver<()>,
) -> ListenerTaskOutput {
    // initialize the session recorder
    let recorder: Box<dyn RuntimeRecorder> = match SessionRecorder::new(app_handle.clone(), session)
    {
        Ok(recorder) => Box::new(recorder),
        Err(error) => {
            return ListenerTaskOutput {
                recorder: None,
                error: Some(format!("Failed to initialize telemetry storage: {error}")),
            }
        }
    };

    let telemetry_app_handle = app_handle.clone();
    let lap_app_handle = app_handle;
    run_listener_with_dependencies(
        recorder,
        sampling_rate,
        &mut shutdown,
        discover_source,
        is_source_process_running,
        move |telemetry| {
            if let Ok(json) = serde_json::to_string(telemetry) {
                let _ = telemetry_app_handle.emit("telemetry", json);
            }
        },
        move |lap| {
            let _ = lap_app_handle.emit("lap_completed", lap);
        },
        SOURCE_RETRY_INTERVAL,
        SOURCE_CONNECTION_TIMEOUT,
    )
    .await
}

/** Runs source discovery and polling with injectable native boundaries for deterministic tests. */
#[allow(clippy::too_many_arguments)]
async fn run_listener_with_dependencies<D, P, T, L>(
    recorder: Box<dyn RuntimeRecorder>,
    sampling_rate: SamplingRate,
    shutdown: &mut oneshot::Receiver<()>,
    mut discover: D,
    mut process_running: P,
    mut on_telemetry: T,
    mut on_lap: L,
    retry_interval: Duration,
    connection_timeout: Duration,
) -> ListenerTaskOutput
where
    D: FnMut() -> Result<Option<ConnectedSource>, TelemetrySourceError>,
    P: FnMut(TelemetrySourceDescriptor) -> bool,
    T: FnMut(&crate::telemetry::model::LiveTelemetrySample),
    L: FnMut(&crate::structs::Lap),
{
    let mut recorder = Some(recorder);
    let deadline = tokio::time::Instant::now() + connection_timeout;
    let (descriptor, mut source) = loop {
        // if the connection deadline has passed, return an error
        if tokio::time::Instant::now() >= deadline {
            return finish_with_error(
                recorder.take(),
                "No supported running game became available before the telemetry connection timed out",
            );
        }

        match discover() {
            Ok(Some(connected)) => break (connected.descriptor, connected.source),
            Ok(None) => {}
            Err(error) if error.kind == TelemetrySourceErrorKind::Fatal => {
                return finish_with_error(recorder.take(), error.to_string())
            }
            Err(_) => {}
        }

        // wait for either the shutdown signal or the retry interval before attempting to connect again
        let wait =
            retry_interval.min(deadline.saturating_duration_since(tokio::time::Instant::now()));
        tokio::select! {
            _ = &mut *shutdown => return finish_without_error(recorder.take()),
            _ = tokio::time::sleep(wait) => {}
        }
    };

    tracing::info!(
        "Connected to {} telemetry with {} ms sampling rate ({:?})",
        source.game_abbreviation(),
        sampling_rate.interval().as_millis(),
        source.capabilities()
    );

    #[cfg(windows)]
    let _timer_resolution_guard = request_high_resolution_timer(sampling_rate);

    // create intervals for sampling telemetry data and checking the source process
    let mut sampling_interval = tokio::time::interval(sampling_rate.interval());
    sampling_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut process_check_interval = tokio::time::interval(retry_interval);
    process_check_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

    // main loop for handling telemetry sampling and source process checks
    loop {
        tokio::select! {
            _ = &mut *shutdown => return finish_without_error(recorder.take()),
            // handle the source process check and disconnection
            _ = process_check_interval.tick() => {
                // if the source process is no longer running, handle the disconnection
                if !process_running(descriptor) {
                    let error = TelemetrySourceError::disconnected(format!(
                        "{} telemetry disconnected because the game process exited",
                        descriptor.game_abbreviation
                    ));

                    return finish_with_error(recorder.take(), error.to_string());
                }
            }

            // handle the telemetry sampling at the specified interval
            _ = sampling_interval.tick() => {
                match source.poll() {
                    Ok(Some(frame)) => {
                        on_telemetry(&frame.telemetry);

                        let Some(active_recorder) = recorder.as_mut() else {
                            return ListenerTaskOutput { recorder: None, error: Some("Telemetry recorder is unavailable".to_string()) };
                        };

                        match active_recorder.process(frame) {
                            // if a lap is completed, emit the event to the frontend
                            Ok(Some(lap)) => {
                                tracing::info!(
                                    session_id = %lap.session_id,
                                    lap_number = lap.lap_number,
                                    lap_time_ms = lap.lap_time,
                                    is_valid = lap.is_valid,
                                    "Lap completed"
                                );
                                on_lap(&lap);
                            }
                            Ok(None) => {}
                            Err(error) => {
                                return finish_with_error(recorder.take(), format!("Failed to record telemetry: {error}"));
                            }
                        }
                    }
                    // if no telemetry frame is available, continue
                    Ok(None) => {}
                    // in case of a transient telemetry read failure, check if the source process is still running and retry after a delay
                    Err(error) if error.kind == TelemetrySourceErrorKind::Transient => {
                        if !process_running(descriptor) {
                            let error = TelemetrySourceError::disconnected(format!(
                                "{} telemetry disconnected because the game process exited",
                                descriptor.game_abbreviation
                            ));

                            return finish_with_error(recorder.take(), error.to_string());
                        }

                        tracing::warn!(
                            error = %error,
                            "Transient telemetry read failure"
                        );
                        tokio::select! {
                            _ = &mut *shutdown => return finish_without_error(recorder.take()),
                            _ = tokio::time::sleep(retry_interval) => {}
                        }
                    }
                    // any other telemetry read failure, handle it as an error
                    Err(error) => return finish_with_error(recorder.take(), error.to_string()),
                }
            }
        }
    }
}

/**
 * Finish the telemetry listener task without an error.
 */
fn finish_without_error(recorder: Option<Box<dyn RuntimeRecorder>>) -> ListenerTaskOutput {
    ListenerTaskOutput {
        recorder: recorder.map(RuntimeRecorder::finish),
        error: None,
    }
}

/**
 * Finish the telemetry listener task with an error.
 */
fn finish_with_error(
    recorder: Option<Box<dyn RuntimeRecorder>>,
    message: impl Into<String>,
) -> ListenerTaskOutput {
    ListenerTaskOutput {
        recorder: recorder.map(RuntimeRecorder::finish),
        error: Some(message.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        query::test_support::{make_lap, make_session},
        telemetry::model::{
            GameStatus, LapEnvironment, LapProgress, LiveTelemetrySample, PhysicsData, SessionData,
            SessionIdentity, StaticData, TelemetryCapabilities,
        },
    };
    use std::{
        collections::VecDeque,
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Arc,
        },
    };

    /** Returns a telemetry source that always fails to connect. */
    fn unused_connect() -> Result<Box<dyn TelemetrySource>, TelemetrySourceError> {
        Err(TelemetrySourceError::unavailable("unused"))
    }

    const TEST_DESCRIPTOR: TelemetrySourceDescriptor = TelemetrySourceDescriptor {
        game_abbreviation: "TEST",
        process_names: &["test-game"],
        connect: unused_connect,
    };

    /** Returns a test source frame with the specified number of completed laps. */
    fn frame(completed_laps: i32) -> SourceFrame {
        SourceFrame {
            telemetry: LiveTelemetrySample {
                physics: PhysicsData {
                    throttle: 0.5,
                    brake: 0.0,
                    fuel: Some(30.0),
                    gear: Some(3),
                    rpm: Some(5000),
                    steering_angle: 0.1,
                    speed: 100.0,
                    tyre_temps: None,
                    tc_level: None,
                    tc_cut_level: None,
                    engine_map: None,
                    abs_level: None,
                    heading: None,
                    pitch: None,
                    roll: None,
                    is_pit_limiter_on: None,
                    air_temp: Some(20.0),
                    road_temp: Some(30.0),
                    brake_bias: None,
                    is_ignition_on: Some(true),
                    is_starter_engine_on: Some(false),
                    is_engine_running: Some(true),
                },
                session: SessionData {
                    game_status: GameStatus::Live,
                    session_type: "practice".into(),
                    current_lap_time: 10_000,
                    is_valid_lap: true,
                    delta_lap_time: None,
                    last_lap_time: 90_000,
                    best_lap_time: Some(90_000),
                    completed_laps,
                    session_time_left: Some(600.0),
                    is_pitting: Some(false),
                    is_in_pit_lane: Some(false),
                    current_sector: Some(1),
                    last_sector_time: Some(30_000),
                    tyre_compound: Some("dry".into()),
                    normalized_track_position: 0.5,
                    active_cars: Some(1),
                    position: Some(1),
                    car_coordinates: None,
                    flag_type: None,
                    wind_speed: Some(1.0),
                    wind_direction: Some(0.0),
                    fuel_estimated_laps: Some(10.0),
                    track_grip: Some("optimal".into()),
                    rain_intensity: Some("none".into()),
                },
                static_info: StaticData {
                    game_name: "Test Game".into(),
                    car_model: "car-1".into(),
                    track_name: "track-1".into(),
                    max_rpm: Some(8000),
                    max_fuel: Some(100.0),
                    is_online: false,
                },
                timestamp: completed_laps as u64 + 1,
            },
            identity: SessionIdentity {
                game_abbreviation: "TEST".into(),
                track_abbreviation: "TRACK".into(),
                layout_name: "Layout".into(),
                car_id: "car-1".into(),
                session_type: "practice".into(),
                is_online: false,
            },
            progress: LapProgress {
                current_lap_time: 10_000,
                last_lap_time: 90_000,
                completed_laps,
                is_valid: true,
                sector_times: [Some(30_000), Some(30_000), Some(30_000)],
            },
            environment: LapEnvironment {
                track_conditions: "dry".into(),
                weather: "clear".into(),
                grip_level: "optimal".into(),
                air_temperature: Some(20.0),
                track_temperature: Some(30.0),
                wind_speed: Some(1.0),
                wind_direction_radians: Some(0.0),
            },
        }
    }

    struct FakeSource {
        polls: VecDeque<Result<Option<SourceFrame>, TelemetrySourceError>>,
    }

    impl TelemetrySource for FakeSource {
        fn game_abbreviation(&self) -> &'static str {
            "TEST"
        }

        fn capabilities(&self) -> TelemetryCapabilities {
            TelemetryCapabilities::default()
        }

        fn poll(&mut self) -> Result<Option<SourceFrame>, TelemetrySourceError> {
            self.polls.pop_front().unwrap_or(Ok(None))
        }
    }

    struct FakeRecorder {
        processed: Arc<AtomicUsize>,
        fail: bool,
        complete_lap: bool,
    }

    impl RuntimeRecorder for FakeRecorder {
        /** Processes a source frame and optionally returns a completed lap event. */
        fn process(&mut self, frame: SourceFrame) -> Result<Option<crate::structs::Lap>, String> {
            self.processed.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err("recorder failed".into());
            }
            Ok(self.complete_lap.then(|| {
                make_lap(
                    "lap-1",
                    &format!("session-{}", frame.progress.completed_laps),
                )
            }))
        }

        /** Finalizes the recorder and returns the outcome of the recorded session. */
        fn finish(self: Box<Self>) -> RecorderOutcome {
            RecorderOutcome {
                session: make_session("session-1", "2026-01-01T00:00:00Z"),
                identity: None,
            }
        }
    }

    /** Creates a fake recorder for testing. */
    fn recorder(processed: Arc<AtomicUsize>) -> Box<dyn RuntimeRecorder> {
        Box::new(FakeRecorder {
            processed,
            fail: false,
            complete_lap: false,
        })
    }

    /** Creates a connected source with the specified poll results for testing. */
    fn connected(polls: Vec<Result<Option<SourceFrame>, TelemetrySourceError>>) -> ConnectedSource {
        ConnectedSource {
            descriptor: TEST_DESCRIPTOR,
            source: Box::new(FakeSource {
                polls: polls.into(),
            }),
        }
    }

    #[test]
    fn sampling_rates_map_to_the_expected_intervals() {
        assert_eq!(SamplingRate::Low.interval(), Duration::from_millis(25));
        assert_eq!(SamplingRate::Medium.interval(), Duration::from_millis(10));
        assert_eq!(SamplingRate::High.interval(), Duration::from_millis(5));
    }

    #[tokio::test]
    async fn runtime_rejects_a_second_start_and_can_restart_after_stop() {
        let runtime = TelemetryRuntime::default();
        runtime
            .start_task(|mut shutdown| async move {
                let _ = (&mut shutdown).await;
                ListenerTaskOutput {
                    recorder: None,
                    error: None,
                }
            })
            .unwrap();
        assert_eq!(
            runtime
                .start_task(|_| async { unreachable!() })
                .unwrap_err(),
            "A telemetry session is already running"
        );
        assert!(runtime.stop().await.unwrap().is_some());
        assert!(runtime.stop().await.unwrap().is_none());

        runtime
            .start_task(|_| async {
                ListenerTaskOutput {
                    recorder: None,
                    error: None,
                }
            })
            .unwrap();
        loop {
            if runtime.take_finished().await.unwrap().is_some() {
                break;
            }
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn concurrent_stops_take_the_listener_only_once() {
        let runtime = Arc::new(TelemetryRuntime::default());
        runtime
            .start_task(|mut shutdown| async move {
                let _ = (&mut shutdown).await;
                ListenerTaskOutput {
                    recorder: None,
                    error: None,
                }
            })
            .unwrap();

        let first_runtime = Arc::clone(&runtime);
        let second_runtime = Arc::clone(&runtime);
        let (first, second) = tokio::join!(first_runtime.stop(), second_runtime.stop());
        let outputs = [first.unwrap(), second.unwrap()];

        assert_eq!(outputs.iter().filter(|output| output.is_some()).count(), 1);
    }

    #[tokio::test]
    async fn listener_join_panics_are_reported_and_release_the_runtime() {
        let runtime = TelemetryRuntime::default();
        runtime
            .start_task(|_| async { panic!("listener panic") })
            .unwrap();
        let error = match runtime.stop().await {
            Err(error) => error,
            Ok(_) => panic!("panicking listener unexpectedly succeeded"),
        };

        assert!(error.contains("Telemetry listener task failed"));
        assert!(runtime.stop().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn shutdown_during_discovery_finishes_the_recorder_without_an_error() {
        let processed = Arc::new(AtomicUsize::new(0));
        let (shutdown_sender, mut shutdown) = oneshot::channel();
        let task = tokio::spawn(async move {
            run_listener_with_dependencies(
                recorder(Arc::clone(&processed)),
                SamplingRate::High,
                &mut shutdown,
                || Ok(None),
                |_| true,
                |_| {},
                |_| {},
                Duration::from_millis(5),
                Duration::from_secs(1),
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        shutdown_sender.send(()).unwrap();

        let output = task.await.unwrap();
        assert!(output.error.is_none());
        assert!(output.recorder.is_some());
    }

    #[tokio::test]
    async fn discovery_timeout_and_fatal_errors_preserve_the_recorder() {
        let (_shutdown_sender, mut shutdown) = oneshot::channel();
        let timed_out = run_listener_with_dependencies(
            recorder(Arc::new(AtomicUsize::new(0))),
            SamplingRate::High,
            &mut shutdown,
            || Ok(None),
            |_| true,
            |_| {},
            |_| {},
            Duration::from_millis(2),
            Duration::from_millis(8),
        )
        .await;
        assert!(timed_out.error.unwrap().contains("timed out"));
        assert!(timed_out.recorder.is_some());

        let (_shutdown_sender, mut shutdown) = oneshot::channel();
        let fatal = run_listener_with_dependencies(
            recorder(Arc::new(AtomicUsize::new(0))),
            SamplingRate::High,
            &mut shutdown,
            || {
                Err(TelemetrySourceError::new(
                    TelemetrySourceErrorKind::Fatal,
                    "fatal connect",
                ))
            },
            |_| true,
            |_| {},
            |_| {},
            Duration::from_millis(1),
            Duration::from_secs(1),
        )
        .await;

        assert_eq!(fatal.error.as_deref(), Some("fatal connect"));
        assert!(fatal.recorder.is_some());
    }

    #[tokio::test]
    async fn polling_emits_telemetry_and_laps_before_a_terminal_source_error() {
        let processed = Arc::new(AtomicUsize::new(0));
        let telemetry_events = Arc::new(AtomicUsize::new(0));
        let lap_events = Arc::new(AtomicUsize::new(0));
        let telemetry_events_for_callback = Arc::clone(&telemetry_events);
        let lap_events_for_callback = Arc::clone(&lap_events);
        let (_shutdown_sender, mut shutdown) = oneshot::channel();
        let mut source = Some(connected(vec![
            Ok(Some(frame(1))),
            Err(TelemetrySourceError::disconnected("source disconnected")),
        ]));
        let output = run_listener_with_dependencies(
            Box::new(FakeRecorder {
                processed: Arc::clone(&processed),
                fail: false,
                complete_lap: true,
            }),
            SamplingRate::High,
            &mut shutdown,
            move || Ok(source.take()),
            |_| true,
            move |_| {
                telemetry_events_for_callback.fetch_add(1, Ordering::SeqCst);
            },
            move |_| {
                lap_events_for_callback.fetch_add(1, Ordering::SeqCst);
            },
            Duration::from_millis(50),
            Duration::from_secs(1),
        )
        .await;

        assert_eq!(processed.load(Ordering::SeqCst), 1);
        assert_eq!(telemetry_events.load(Ordering::SeqCst), 1);
        assert_eq!(lap_events.load(Ordering::SeqCst), 1);
        assert_eq!(output.error.as_deref(), Some("source disconnected"));
    }

    #[tokio::test]
    async fn process_exit_and_recorder_failures_finish_with_specific_errors() {
        let (_shutdown_sender, mut shutdown) = oneshot::channel();
        let mut source = Some(connected(vec![Ok(None)]));
        let process_checks = Arc::new(AtomicUsize::new(0));
        let checks = Arc::clone(&process_checks);
        let exited = run_listener_with_dependencies(
            recorder(Arc::new(AtomicUsize::new(0))),
            SamplingRate::High,
            &mut shutdown,
            move || Ok(source.take()),
            move |_| {
                checks.fetch_add(1, Ordering::SeqCst);
                false
            },
            |_| {},
            |_| {},
            Duration::from_millis(2),
            Duration::from_secs(1),
        )
        .await;

        assert!(exited.error.unwrap().contains("game process exited"));
        assert!(process_checks.load(Ordering::SeqCst) >= 1);

        let (_shutdown_sender, mut shutdown) = oneshot::channel();
        let mut source = Some(connected(vec![Ok(Some(frame(1)))]));
        let failed = run_listener_with_dependencies(
            Box::new(FakeRecorder {
                processed: Arc::new(AtomicUsize::new(0)),
                fail: true,
                complete_lap: false,
            }),
            SamplingRate::High,
            &mut shutdown,
            move || Ok(source.take()),
            |_| true,
            |_| {},
            |_| {},
            Duration::from_millis(50),
            Duration::from_secs(1),
        )
        .await;

        assert_eq!(
            failed.error.as_deref(),
            Some("Failed to record telemetry: recorder failed")
        );
    }

    #[tokio::test]
    async fn transient_poll_errors_retry_while_the_process_remains_running() {
        let processed = Arc::new(AtomicUsize::new(0));
        let (_shutdown_sender, mut shutdown) = oneshot::channel();
        let mut source = Some(connected(vec![
            Err(TelemetrySourceError::transient("temporary")),
            Ok(Some(frame(1))),
            Err(TelemetrySourceError::disconnected("finished")),
        ]));
        let output = run_listener_with_dependencies(
            recorder(Arc::clone(&processed)),
            SamplingRate::High,
            &mut shutdown,
            move || Ok(source.take()),
            |_| true,
            |_| {},
            |_| {},
            Duration::from_millis(2),
            Duration::from_secs(1),
        )
        .await;

        assert_eq!(processed.load(Ordering::SeqCst), 1);
        assert_eq!(output.error.as_deref(), Some("finished"));
    }

    #[tokio::test]
    async fn shutdown_wins_while_waiting_after_a_transient_error() {
        let processed = Arc::new(AtomicUsize::new(0));
        let (shutdown_sender, mut shutdown) = oneshot::channel();
        let mut source = Some(connected(vec![Err(TelemetrySourceError::transient(
            "temporary",
        ))]));
        let started = Arc::new(AtomicBool::new(false));
        let started_for_check = Arc::clone(&started);
        let task = tokio::spawn(async move {
            run_listener_with_dependencies(
                recorder(processed),
                SamplingRate::High,
                &mut shutdown,
                move || Ok(source.take()),
                move |_| {
                    started_for_check.store(true, Ordering::SeqCst);
                    true
                },
                |_| {},
                |_| {},
                Duration::from_millis(100),
                Duration::from_secs(1),
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(15)).await;
        shutdown_sender.send(()).unwrap();

        let output = task.await.unwrap();
        assert!(output.error.is_none());
        assert!(started.load(Ordering::SeqCst));
    }
}
