use std::path::Path;
use tauri::AppHandle;
use uuid::Uuid;

use crate::{
    structs::{Lap, Session},
    telemetry::model::{
        ActiveTelemetryLap, LapTracker, LapTransition, RecorderOutcome, SessionRecorder,
        SourceFrame,
    },
    telemetry::storage::{
        append_telemetry_to_file, compress_file, delete_file_if_exists,
        get_lap_telemetry_path_in_directory, get_telemetry_directory,
    },
};

impl ActiveTelemetryLap {
    /**
     * Creates a new instance of `ActiveTelemetryLap`.
     *
     * # Arguments
     * `app_handle` - The handle to the application.
     * `session_id` - The ID of the session associated with the lap.
     * `lap_type` - The type of the lap (e.g., "out" or "timed").
     *
     * # Returns
     * A `Result` containing the new `ActiveTelemetryLap` instance if successful, or an error message otherwise.
     */
    fn new(telemetry_directory: &Path, session_id: &str, lap_type: &str) -> Result<Self, String> {
        let lap_id = Uuid::new_v4().to_string();
        let path = get_lap_telemetry_path_in_directory(
            telemetry_directory,
            session_id,
            lap_type,
            &lap_id,
        )?;

        Ok(Self {
            lap_id,
            lap_type: lap_type.to_string(),
            path,
        })
    }
}

impl LapTracker {
    /**
     * Observes the current frame and updates the lap tracker accordingly.
     *
     * # Arguments
     * `frame` - The current source frame containing telemetry data.
     *
     * # Returns
     * A `LapTransition` indicating what changed after processing the frame.
     */
    fn observe(&mut self, frame: &SourceFrame) -> LapTransition {
        // if the lap tracker has not been initialized, set the initial values based on the current frame
        if !self.initialized {
            self.current_lap_number = frame.progress.completed_laps;
            self.current_lap_valid = true;
            self.previous_lap_time = Some(frame.progress.current_lap_time);
            self.initialized = true;
        }

        // if the current lap number is 0 and the previous lap time indicates a new timed lap has started,
        // that means the first timed lap has started
        let first_timed_lap_started = self.current_lap_number == 0
            && !self.first_timed_lap_started
            && self
                .previous_lap_time
                .is_some_and(|previous| previous > frame.progress.current_lap_time)
            && frame.progress.current_lap_time < 1000;

        if first_timed_lap_started {
            self.first_timed_lap_started = true;
            self.current_lap_valid = true;
        }

        self.previous_lap_time = Some(frame.progress.current_lap_time);

        // if a lap has been completed, update the current lap number and validity
        let completed_lap = if frame.progress.completed_laps > self.current_lap_number {
            self.current_lap_number = frame.progress.completed_laps;
            let completed = Some((self.current_lap_number, self.current_lap_valid));
            self.current_lap_valid = true;
            completed
        } else {
            None
        };

        // if the current frame is invalid, mark the current lap as invalid
        if !frame.progress.is_valid {
            self.current_lap_valid = false;
        }

        // if the current lap number is 0 and the current lap time is less than 1000ms, mark the current lap as valid
        // this is needed to ensure that the first lap is considered valid even if the outlap was invalid
        if self.current_lap_number == 0 && frame.progress.current_lap_time < 1000 {
            self.current_lap_valid = true;
        }

        LapTransition {
            first_timed_lap_started,
            completed_lap,
        }
    }
}

impl SessionRecorder {
    /**
     * Creates a new session recorder instance.
     *
     * # Arguments
     * `app_handle` - The handle to the application.
     * `session` - The session data to be recorded.
     *
     * # Returns
     * A `Result` containing the new `SessionRecorder` instance if successful, or an error message otherwise.
     */
    pub fn new(app_handle: AppHandle, session: Session) -> Result<Self, String> {
        let telemetry_directory = get_telemetry_directory(&app_handle)?;
        Self::new_in_directory(telemetry_directory, session)
    }

    fn new_in_directory(
        telemetry_directory: impl Into<std::path::PathBuf>,
        session: Session,
    ) -> Result<Self, String> {
        let telemetry_directory = telemetry_directory.into();
        let active_lap = ActiveTelemetryLap::new(&telemetry_directory, &session.id, "out")?;

        Ok(Self {
            telemetry_directory,
            active_lap,
            tracker: LapTracker::default(),
            session,
            identity: None,
        })
    }

    /**
     * Processes a new telemetry frame.
     *
     * # Arguments
     * `frame` - The telemetry frame to be processed.
     *
     * # Returns
     * A `Result` containing an `Option<Lap>` if a lap was completed, or an error message otherwise.
     */
    pub fn process(&mut self, frame: SourceFrame) -> Result<Option<Lap>, String> {
        // if the session identity has not been set, initialize it with the current frame's identity
        if self.identity.is_none() {
            tracing::info!(
                session_id = %self.session.id,
                game = %frame.identity.game_abbreviation,
                track = %frame.identity.track_abbreviation,
                layout = %frame.identity.layout_name,
                car_id = %frame.identity.car_id,
                session_type = %frame.identity.session_type,
                is_online = frame.identity.is_online,
                "Telemetry recording identity detected"
            );
            self.session.session_type = frame.identity.session_type.clone();
            self.session.is_online = frame.identity.is_online;
            self.identity = Some(frame.identity.clone());
        }

        // observe the current frame and determine if any lap transitions have occurred
        let transition = self.tracker.observe(&frame);

        // if the first timed lap has started and the current active lap is an out lap, finish the active lap and start a new timed lap
        if transition.first_timed_lap_started && self.active_lap.lap_type == "out" {
            self.finish_active_lap()?;
            self.active_lap =
                ActiveTelemetryLap::new(&self.telemetry_directory, &self.session.id, "timed")?;
        }

        // if a lap has been completed, create a new Lap instance with the relevant data and update the session's lap list
        let completed_lap = if let Some((lap_number, is_valid)) = transition.completed_lap {
            let lap = Lap {
                id: self.active_lap.lap_id.clone(),
                session_id: self.session.id.clone(),
                lap_number,
                lap_time: frame.progress.last_lap_time,
                sector1_time: frame.progress.sector_times[0].unwrap_or(0),
                sector2_time: frame.progress.sector_times[1].unwrap_or(0),
                sector3_time: frame.progress.sector_times[2].unwrap_or(0),
                is_valid,
                setup_id: None,
                track_conditions: frame.environment.track_conditions.clone(),
                weather: frame.environment.weather.clone(),
                air_temperature: frame.environment.air_temperature.unwrap_or(0.0),
                track_temperature: frame.environment.track_temperature.unwrap_or(0.0),
                grip_level: frame.environment.grip_level.clone(),
                rubber_level: 0.0,
                wind_speed: frame.environment.wind_speed.unwrap_or(0.0),
                wind_direction: cardinal_wind_direction(frame.environment.wind_direction_radians),
            };

            self.session.laps.push(lap.clone());
            self.finish_active_lap()?;
            self.active_lap =
                ActiveTelemetryLap::new(&self.telemetry_directory, &self.session.id, "timed")?;

            Some(lap)
        } else {
            None
        };

        // convert the current frame's telemetry data into a storable format
        let stored = frame.telemetry.into_stored(
            self.session.id.clone(),
            self.active_lap.lap_id.clone(),
            self.active_lap.lap_type.clone(),
        );

        // append telemetry data to the active lap's telemetry file
        append_telemetry_to_file(&self.active_lap.path, &stored)?;

        Ok(completed_lap)
    }

    /**
     * Finishes the current session and cleans up any remaining telemetry files.
     *
     * # Returns
     * A `RecorderOutcome` containing the final session and identity information.
     */
    pub fn finish(self) -> RecorderOutcome {
        // attempt to delete the active lap's telemetry file if it exists
        if let Err(error) = delete_file_if_exists(&self.active_lap.path) {
            tracing::warn!(
                error = %error,
                "Failed to delete partial telemetry file '{}'",
                self.active_lap.path.display()
            );
        }

        RecorderOutcome {
            session: self.session,
            identity: self.identity,
        }
    }

    /**
     * Finishes the current active lap by compressing its telemetry file if it exists.
     *
     * # Returns
     * A `Result` indicating success or an error message if the compression fails.
     */
    fn finish_active_lap(&self) -> Result<(), String> {
        if self.active_lap.path.exists() {
            compress_file(&self.active_lap.path)?;
        }

        Ok(())
    }
}

/**
 * Converts a wind direction in radians to a cardinal direction string.
 *
 * # Arguments
 * `radians` - The wind direction in radians, or `None` if unknown.
 *
 * # Returns
 * A `String` representing the cardinal wind direction (e.g., "n", "ne", "e", etc.).
 */
fn cardinal_wind_direction(radians: Option<f32>) -> String {
    // return "n" as a default direction if the input is None
    let Some(radians) = radians else {
        return "n".to_string();
    };

    let degrees = radians.to_degrees().rem_euclid(360.0);
    let direction = match degrees {
        value if !(22.5..337.5).contains(&value) => "n",
        value if value < 67.5 => "ne",
        value if value < 112.5 => "e",
        value if value < 157.5 => "se",
        value if value < 202.5 => "s",
        value if value < 247.5 => "sw",
        value if value < 292.5 => "w",
        _ => "nw",
    };

    direction.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::make_session;
    use crate::telemetry::model::{
        FlagType, GameStatus, LapEnvironment, LapProgress, LiveTelemetrySample, PhysicsData,
        SessionData, SessionIdentity, SourceFrame, StaticData,
    };
    use flate2::read::GzDecoder;
    use std::{fs, io::Read};

    /**
     * Creates a new `SourceFrame` with the specified current time, completed laps, and validity status.
     *
     * # Arguments
     * `current_time` - The current lap time.
     * `completed_laps` - The number of laps completed.
     * `is_valid` - Whether the current lap is valid.
     *
     * # Returns
     * A `SourceFrame` initialized with the specified parameters.
     */
    fn frame(current_time: i32, completed_laps: i32, is_valid: bool) -> SourceFrame {
        let telemetry = LiveTelemetrySample {
            physics: PhysicsData {
                throttle: 0.5,
                brake: 0.0,
                fuel: None,
                gear: None,
                rpm: None,
                steering_angle: 0.0,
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
                air_temp: None,
                road_temp: None,
                brake_bias: None,
                is_ignition_on: None,
                is_starter_engine_on: None,
                is_engine_running: None,
            },
            session: SessionData {
                game_status: GameStatus::Live,
                session_type: "Practice".to_string(),
                current_lap_time: current_time,
                is_valid_lap: is_valid,
                delta_lap_time: None,
                last_lap_time: 90000,
                best_lap_time: None,
                completed_laps,
                session_time_left: None,
                is_pitting: None,
                is_in_pit_lane: None,
                current_sector: None,
                last_sector_time: None,
                tyre_compound: None,
                normalized_track_position: 0.5,
                active_cars: None,
                position: None,
                car_coordinates: None,
                flag_type: Some(FlagType::NoFlag),
                wind_speed: None,
                wind_direction: None,
                fuel_estimated_laps: None,
                track_grip: None,
                rain_intensity: None,
            },
            static_info: StaticData {
                game_name: "game".to_string(),
                car_model: "car".to_string(),
                track_name: "track".to_string(),
                max_rpm: None,
                max_fuel: None,
                is_online: false,
            },
            timestamp: 1,
        };

        SourceFrame {
            telemetry,
            identity: SessionIdentity {
                game_abbreviation: "game".to_string(),
                track_abbreviation: "track".to_string(),
                layout_name: "GP".to_string(),
                car_id: "car".to_string(),
                session_type: "practice".to_string(),
                is_online: false,
            },
            progress: LapProgress {
                current_lap_time: current_time,
                last_lap_time: 90000,
                completed_laps,
                is_valid,
                sector_times: [Some(30000), Some(30000), Some(30000)],
            },
            environment: LapEnvironment {
                track_conditions: "dry".to_string(),
                weather: "Dry".to_string(),
                grip_level: "high".to_string(),
                air_temperature: None,
                track_temperature: None,
                wind_speed: None,
                wind_direction_radians: None,
            },
        }
    }

    #[test]
    /**
     * Tests that the `cardinal_wind_direction` function correctly handles negative and wrapped angles.
     */
    fn wind_direction_handles_negative_and_wrapped_angles() {
        assert_eq!(cardinal_wind_direction(Some(0.0)), "n");
        assert_eq!(cardinal_wind_direction(Some((-90.0_f32).to_radians())), "w");
        assert_eq!(cardinal_wind_direction(Some((450.0_f32).to_radians())), "e");
        assert_eq!(cardinal_wind_direction(None), "n");
    }

    #[test]
    /**
     * Tests that the `cardinal_wind_direction` function correctly maps all wind direction sectors.
     */
    fn wind_direction_maps_every_cardinal_sector() {
        for (degrees, expected) in [
            (0.0_f32, "n"),
            (45.0, "ne"),
            (90.0, "e"),
            (135.0, "se"),
            (180.0, "s"),
            (225.0, "sw"),
            (270.0, "w"),
            (315.0, "nw"),
            (360.0, "n"),
        ] {
            assert_eq!(
                cardinal_wind_direction(Some(degrees.to_radians())),
                expected
            );
        }
    }

    #[test]
    /**
     * Tests that the `LapTracker` correctly detects the first timed lap and preserves accumulated invalidity.
     */
    fn lap_tracker_detects_first_timed_lap_and_preserves_accumulated_invalidity() {
        let mut tracker = LapTracker::default();
        assert_eq!(
            tracker.observe(&frame(5000, 0, true)),
            LapTransition::default()
        );

        let transition = tracker.observe(&frame(100, 0, true));
        assert!(transition.first_timed_lap_started);
        assert_eq!(transition.completed_lap, None);

        tracker.observe(&frame(40000, 0, false));
        let transition = tracker.observe(&frame(50, 1, true));
        assert_eq!(transition.completed_lap, Some((1, false)));

        let transition = tracker.observe(&frame(50, 2, true));
        assert_eq!(transition.completed_lap, Some((2, true)));
    }

    #[test]
    /**
     * Tests that the `LapTracker` correctly handles initial frames and non-transitions.
     */
    fn lap_tracker_handles_initial_frames_and_non_transitions() {
        let mut tracker = LapTracker::default();

        assert_eq!(
            tracker.observe(&frame(500, 0, false)),
            LapTransition::default()
        );
        assert!(tracker.initialized);
        assert!(tracker.current_lap_valid);

        assert_eq!(
            tracker.observe(&frame(1500, 0, true)),
            LapTransition::default()
        );
        assert!(!tracker.first_timed_lap_started);

        let transition = tracker.observe(&frame(100, 0, true));
        assert!(transition.first_timed_lap_started);
        assert_eq!(transition.completed_lap, None);
    }

    #[test]
    fn recorder_writes_transitions_compresses_completed_laps_and_cleans_partial_lap() {
        let directory = tempfile::tempdir().unwrap();
        let mut recorder = SessionRecorder::new_in_directory(
            directory.path(),
            make_session("recorded-session", "2026-01-01T00:10:00Z"),
        )
        .unwrap();
        let out_path = recorder.active_lap.path.clone();

        assert!(recorder.process(frame(5_000, 0, true)).unwrap().is_none());
        assert!(out_path.exists());

        assert!(recorder.process(frame(100, 0, true)).unwrap().is_none());

        let timed_path = recorder.active_lap.path.clone();
        let timed_lap_id = recorder.active_lap.lap_id.clone();
        assert!(!out_path.exists());
        assert!(out_path.with_extension("jsonl.gz").exists());

        recorder.process(frame(40_000, 0, false)).unwrap();
        let completed = recorder.process(frame(50, 1, true)).unwrap().unwrap();
        assert_eq!(completed.id, timed_lap_id);
        assert!(!completed.is_valid);
        assert_eq!(recorder.session.session_type, "practice");
        assert_eq!(recorder.identity.as_ref().unwrap().car_id, "car");
        assert!(!timed_path.exists());

        let mut compressed = String::new();
        GzDecoder::new(fs::File::open(timed_path.with_extension("jsonl.gz")).unwrap())
            .read_to_string(&mut compressed)
            .unwrap();
        assert_eq!(compressed.lines().count(), 2);
        assert!(compressed.lines().all(|line| {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            value["lap_id"] == timed_lap_id && value["lap_type"] == "timed"
        }));

        let partial_path = recorder.active_lap.path.clone();
        assert!(partial_path.exists());

        let outcome = recorder.finish();
        assert!(!partial_path.exists());
        assert_eq!(outcome.session.laps.len(), 1);
        assert_eq!(outcome.identity.unwrap().track_abbreviation, "track");
    }
}
