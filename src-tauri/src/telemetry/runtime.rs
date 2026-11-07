use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::{sync::oneshot, time::MissedTickBehavior};

use crate::{
    structs::Session,
    telemetry::model::{
        ListenerTaskOutput, RunningListener, SamplingRate, SessionRecorder, TelemetryRuntime,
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
    pub fn start(&self, app_handle: AppHandle, sampling_rate: SamplingRate, session: Session) -> Result<(), String> {
        let mut listener = self.listener.lock()
            .map_err(|e| e.to_string())?;

        // if a telemetry session is already running, return an error
        if listener.is_some() {
            return Err("A telemetry session is already running".to_string());
        }

        // get the shutdown channel and its receiver for the listener task
        let (shutdown, shutdown_receiver) = oneshot::channel();

        let task_app_handle = app_handle.clone();

        // spawn the listener task
        let handle = tokio::spawn(async move {
            let output = run_listener(
                task_app_handle.clone(),
                sampling_rate,
                session,
                shutdown_receiver,
            )
            .await;

            // if the listener task encountered an error, print it and emit a connection failed event
            if let Some(message) = output.error.as_ref() {
                tracing::error!("{message}");
                let _ = task_app_handle.emit("telemetry_connection_failed", message);
            }

            // else return the output of the listener task
            output
        });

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
        let running_listener = self.listener
            .lock()
            .map_err(|e| e.to_string())?
            .take();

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
            let mut listener = self.listener
                .lock()
                .map_err(|e| e.to_string())?;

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
    let recorder = match SessionRecorder::new(app_handle.clone(), session) {
        Ok(recorder) => recorder,
        Err(error) => {
            return ListenerTaskOutput {
                recorder: None,
                error: Some(format!("Failed to initialize telemetry storage: {error}")),
            }
        }
    };

    // wrap the recorder in an `Option` so it can be taken when finishing with an error or shutdown
    let mut recorder = Some(recorder);

    let deadline = tokio::time::Instant::now() + SOURCE_CONNECTION_TIMEOUT;
    let (descriptor, mut source) = loop {
        // if the connection deadline has passed, return an error
        if tokio::time::Instant::now() >= deadline {
            return finish_with_error(
                recorder.take(),
                "No supported running game became available before the telemetry connection timed out",
            );
        }

        // get the list of running telemetry sources
        let matches = running_sources();

        // if more than one telemetry source (game) is running, return an error
        if matches.len() > 1 {
            let games = matches
                .iter()
                .map(|source| source.game_abbreviation)
                .collect::<Vec<_>>()
                .join(", ");

            return finish_with_error(
                recorder.take(),
                format!(
                    "Multiple supported games are running ({games}); close all but one and retry"
                ),
            );
        }

        // if only one telemetry source is running, attempt to connect to it
        if let Some(descriptor) = matches.first().copied() {
            match (descriptor.connect)() {
                // if the connection is successful, break out of the loop with the descriptor and source
                Ok(source) => break (descriptor, source),
                Err(error) if error.kind == TelemetrySourceErrorKind::Fatal => {
                    return finish_with_error(recorder.take(), error.to_string())
                }
                Err(_) => {}
            }
        }

        // wait for either the shutdown signal or the retry interval before attempting to connect again
        let wait = SOURCE_RETRY_INTERVAL
            .min(deadline.saturating_duration_since(tokio::time::Instant::now()));
        tokio::select! {
            _ = &mut shutdown => return finish_without_error(recorder.take()),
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
    let mut process_check_interval = tokio::time::interval(SOURCE_RETRY_INTERVAL);
    process_check_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

    // main loop for handling telemetry sampling and source process checks
    loop {
        tokio::select! {
            _ = &mut shutdown => return finish_without_error(recorder.take()),
            // handle the source process check and disconnection
            _ = process_check_interval.tick() => {
                // if the source process is no longer running, handle the disconnection
                if !is_source_process_running(descriptor) {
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
                        // serialize the telemetry frame to JSON and emit it to the frontend
                        if let Ok(json) = serde_json::to_string(&frame.telemetry) {
                            let _ = app_handle.emit("telemetry", json);
                        }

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
                                let _ = app_handle.emit("lap_completed", &lap);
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
                        if !is_source_process_running(descriptor) {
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
                            _ = &mut shutdown => return finish_without_error(recorder.take()),
                            _ = tokio::time::sleep(SOURCE_RETRY_INTERVAL) => {}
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
fn finish_without_error(recorder: Option<SessionRecorder>) -> ListenerTaskOutput {
    ListenerTaskOutput {
        recorder: recorder.map(SessionRecorder::finish),
        error: None,
    }
}

/**
 * Finish the telemetry listener task with an error.
 */
fn finish_with_error(recorder: Option<SessionRecorder>, message: impl Into<String>) -> ListenerTaskOutput {
    ListenerTaskOutput {
        recorder: recorder.map(SessionRecorder::finish),
        error: Some(message.into()),
    }
}
