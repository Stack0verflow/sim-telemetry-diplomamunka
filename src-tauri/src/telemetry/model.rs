use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex, time::Duration};
use tokio::{sync::oneshot, task::JoinHandle};

use crate::structs::Session;

/* Telemetry-related constants */
pub const SOURCE_RETRY_INTERVAL: Duration = Duration::from_secs(1);
pub const SOURCE_CONNECTION_TIMEOUT: Duration = Duration::from_secs(120);

#[cfg(windows)]
pub const WINDOWS_TIMER_RESOLUTION_MS: u32 = 1;

/* Telemetry-related enums or types */
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SamplingRate {
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelemetrySourceErrorKind {
    Unavailable,
    Transient,
    Disconnected,
    Fatal,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameStatus {
    Off,
    Replay,
    Live,
    Pause,
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagType {
    #[serde(rename = "No Flag")]
    NoFlag,
    #[serde(rename = "Blue Flag")]
    Blue,
    #[serde(rename = "Yellow Flag")]
    Yellow,
    #[serde(rename = "Black Flag")]
    Black,
    #[serde(rename = "White Flag")]
    White,
    #[serde(rename = "Checkered Flag")]
    Checkered,
    #[serde(rename = "Penalty Flag")]
    Penalty,
    #[serde(rename = "Green Flag")]
    Green,
    #[serde(rename = "Orange Flag")]
    Orange,
    #[serde(other)]
    Unknown,
}

/**
 * Factory function that connects to a game and returns its telemetry source through the shared interface.
 *
 * Returns a boxed telemetry source if the connection is successful, or an error otherwise.
 * With using `Box<dyn TelemetrySource>`, the caller can work with different telemetry sources through a common interface.
 */
pub type ConnectSource = fn() -> Result<Box<dyn TelemetrySource>, TelemetrySourceError>;

/* Telemetry-related traits */

/**
 * This trait defines the common interface that all telemetry sources must implement.
 *
 * `game_abbreviation` is a string representing the short name of the game,
 * `capabilities` represent the optional features supported by the telemetry source,
 * and `poll` is the method used to retrieve the latest telemetry data from the source.
 */
pub trait TelemetrySource: Send {
    fn game_abbreviation(&self) -> &'static str;
    fn capabilities(&self) -> TelemetryCapabilities;
    fn poll(&mut self) -> Result<Option<SourceFrame>, TelemetrySourceError>;
}

/* Telemetry-related structs */

/**
 * Represents a three-dimensional vector with `x`, `y`, and `z` components.
 */
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Vector3d {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/**
 * Custom implementation for the Vector3d struct
 */
impl Vector3d {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

#[cfg(windows)]
pub struct WindowsTimerResolution;

/**
 * Represents a running listener that handles telemetry events asynchronously.
 *
 * `shutdown` is an optional channel sender used to signal the listener to stop.
 * `handle` is the join handle for the listener task, which returns a `ListenerTaskOutput` when completed.
 */
pub struct RunningListener {
    pub shutdown: Option<oneshot::Sender<()>>,
    pub handle: JoinHandle<ListenerTaskOutput>,
}

/**
 * Represents the output of a listener task, including the recorder outcome and any error that occurred.
 */
pub struct ListenerTaskOutput {
    pub recorder: Option<RecorderOutcome>,
    pub error: Option<String>,
}

/**
 * Represents the telemetry runtime, which manages the running listener for telemetry events.
 */
#[derive(Default)]
pub struct TelemetryRuntime {
    pub listener: Mutex<Option<RunningListener>>,
}

/**
 * Represents an error that can occur when interacting with a telemetry source.
 */
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelemetrySourceError {
    pub kind: TelemetrySourceErrorKind,
    pub message: String,
}

/**
 * Represents a descriptor for a telemetry source.
 *
 * `game_abbreviation` is the short name of the game associated with the telemetry source.
 * `process_names` is a list of process names that the telemetry source can connect to.
 * `connect` is the function used to establish a connection to the telemetry source.
 */
#[derive(Clone, Copy)]
pub struct TelemetrySourceDescriptor {
    pub game_abbreviation: &'static str,
    pub process_names: &'static [&'static str],
    pub connect: ConnectSource,
}

/**
 * Represents a single telemetry timestamp.
 */
#[derive(Deserialize)]
pub struct TelemetryTimestamp {
    pub timestamp: u64,
}

/**
 * Represents an active telemetry lap, including its ID, type, and file path.
 */
pub struct ActiveTelemetryLap {
    pub lap_id: String,
    pub lap_type: String,
    pub path: PathBuf,
}

/**
 * Describes what changed after the recorder processes one telemetry sample.
 *
 * `first_timed_lap_started` indicates whether the first timed lap has started.
 * `completed_lap` contains the lap number and validity of the completed timed lap.
 */
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LapTransition {
    pub first_timed_lap_started: bool,
    pub completed_lap: Option<(i32, bool)>,
}

/**
 * Stores the current state of the lap.
 *
 * `current_lap_number` is the number of the current lap, if it changes, it indicates a new lap has started.
 * `current_lap_valid` indicates whether the current lap is valid.
 * `previous_lap_time` stores the time of the previous lap, if available.
 * `first_timed_lap_started` indicates whether the first timed lap has started.
 * `initialized` indicates whether the lap tracker has been initialized.
 */
#[derive(Default)]
pub struct LapTracker {
    pub current_lap_number: i32,
    pub current_lap_valid: bool,
    pub previous_lap_time: Option<i32>,
    pub first_timed_lap_started: bool,
    pub initialized: bool,
}

/**
 * Represents the outcome of a recorded session.
 *
 * `session` is the recorded session data.
 * `identity` is the game-neutral information supplied by the active adapter.
 */
pub struct RecorderOutcome {
    pub session: Session,
    pub identity: Option<SessionIdentity>,
}

/**
 * Represents the session recorder, which manages the recording of telemetry data.
 *
 * `telemetry_directory` is the directory where lap telemetry is written.
 * `active_lap` is the currently active telemetry lap.
 * `tracker` is the lap tracker that keeps track of lap states.
 * `session` is the current session data.
 * `identity` is the optional identity of the session.
 */
pub struct SessionRecorder {
    pub telemetry_directory: PathBuf,
    pub active_lap: ActiveTelemetryLap,
    pub tracker: LapTracker,
    pub session: Session,
    pub identity: Option<SessionIdentity>,
}

/**
 * Represents the values of the four wheels of a vehicle.
 */
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq)]
pub struct WheelValues {
    pub front_left: f32,
    pub front_right: f32,
    pub rear_left: f32,
    pub rear_right: f32,
}

/**
 * Custom implementation for creating a new instance of `WheelValues`.
 */
impl WheelValues {
    pub const fn new(front_left: f32, front_right: f32, rear_left: f32, rear_right: f32) -> Self {
        Self {
            front_left,
            front_right,
            rear_left,
            rear_right,
        }
    }
}

/**
 * Represents a single sample of live telemetry data, including physics, session, and static information, along with a timestamp.
 */
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct LiveTelemetrySample {
    pub physics: PhysicsData,
    pub session: SessionData,
    pub static_info: StaticData,
    pub timestamp: u64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct PhysicsData {
    pub throttle: f32,
    pub brake: f32,
    pub fuel: Option<f32>,
    pub gear: Option<i32>,
    pub rpm: Option<i32>,
    pub steering_angle: f32,
    pub speed: f32,
    pub tyre_temps: Option<WheelValues>,
    pub tc_level: Option<i32>,
    pub tc_cut_level: Option<i32>,
    pub engine_map: Option<i32>,
    pub abs_level: Option<i32>,
    pub heading: Option<f32>,
    pub pitch: Option<f32>,
    pub roll: Option<f32>,
    pub is_pit_limiter_on: Option<bool>,
    pub air_temp: Option<f32>,
    pub road_temp: Option<f32>,
    pub brake_bias: Option<f32>,
    pub is_ignition_on: Option<bool>,
    pub is_starter_engine_on: Option<bool>,
    pub is_engine_running: Option<bool>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct SessionData {
    pub game_status: GameStatus,
    pub session_type: String,
    pub current_lap_time: i32,
    pub is_valid_lap: bool,
    pub delta_lap_time: Option<i32>,
    pub last_lap_time: i32,
    pub best_lap_time: Option<i32>,
    pub completed_laps: i32,
    pub session_time_left: Option<f32>,
    pub is_pitting: Option<bool>,
    pub is_in_pit_lane: Option<bool>,
    pub current_sector: Option<i32>,
    pub last_sector_time: Option<i32>,
    pub tyre_compound: Option<String>,
    pub normalized_track_position: f32,
    pub active_cars: Option<i32>,
    pub position: Option<i32>,
    pub car_coordinates: Option<Vector3d>,
    pub flag_type: Option<FlagType>,
    pub wind_speed: Option<f32>,
    pub wind_direction: Option<f32>,
    pub fuel_estimated_laps: Option<f32>,
    pub track_grip: Option<String>,
    pub rain_intensity: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct StaticData {
    pub game_name: String,
    pub car_model: String,
    pub track_name: String,
    pub max_rpm: Option<i32>,
    pub max_fuel: Option<f32>,
    pub is_online: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct StoredTelemetrySample {
    pub physics: PhysicsData,
    pub session: StoredSessionData,
    pub static_info: StoredStaticData,
    pub timestamp: u64,
    pub session_id: String,
    pub lap_id: String,
    pub lap_type: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct StoredSessionData {
    pub game_status: GameStatus,
    pub is_pitting: Option<bool>,
    pub is_in_pit_lane: Option<bool>,
    pub current_sector: Option<i32>,
    pub tyre_compound: Option<String>,
    pub normalized_track_position: f32,
    pub active_cars: Option<i32>,
    pub position: Option<i32>,
    pub car_coordinates: Option<Vector3d>,
    pub flag_type: Option<FlagType>,
    pub wind_speed: Option<f32>,
    pub wind_direction: Option<f32>,
    pub fuel_estimated_laps: Option<f32>,
    pub track_grip: Option<String>,
    pub rain_intensity: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct StoredStaticData {
    pub max_rpm: Option<i32>,
    pub max_fuel: Option<f32>,
}

impl LiveTelemetrySample {
    /**
     * Converts a `LiveTelemetrySample` into a `StoredTelemetrySample`.
     *
     * # Arguments
     * * `session_id` - The ID of the session.
     * * `lap_id` - The ID of the lap.
     * * `lap_type` - The type of the lap.
     *
     * # Returns
     * A `StoredTelemetrySample` containing the converted data.
     */
    pub fn into_stored(
        self,
        session_id: String,
        lap_id: String,
        lap_type: String,
    ) -> StoredTelemetrySample {
        StoredTelemetrySample {
            physics: self.physics,
            session: StoredSessionData {
                game_status: self.session.game_status,
                is_pitting: self.session.is_pitting,
                is_in_pit_lane: self.session.is_in_pit_lane,
                current_sector: self.session.current_sector,
                tyre_compound: self.session.tyre_compound,
                normalized_track_position: self.session.normalized_track_position,
                active_cars: self.session.active_cars,
                position: self.session.position,
                car_coordinates: self.session.car_coordinates,
                flag_type: self.session.flag_type,
                wind_speed: self.session.wind_speed,
                wind_direction: self.session.wind_direction,
                fuel_estimated_laps: self.session.fuel_estimated_laps,
                track_grip: self.session.track_grip,
                rain_intensity: self.session.rain_intensity,
            },
            static_info: StoredStaticData {
                max_rpm: self.static_info.max_rpm,
                max_fuel: self.static_info.max_fuel,
            },
            timestamp: self.timestamp,
            session_id,
            lap_id,
            lap_type,
        }
    }
}

/**
 * Represents the capabilities of the telemetry system, indicating which features are supported.
 */
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TelemetryCapabilities {
    pub sectors: bool,
    pub world_coordinates: bool,
    pub tyre_temperatures: bool,
    pub assists: bool,
    pub weather: bool,
    pub fuel: bool,
}

/**
 * Represents the identity of a session, including game, track, car, and session details.
 */
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionIdentity {
    pub game_abbreviation: String,
    pub track_abbreviation: String,
    pub layout_name: String,
    pub car_id: String,
    pub session_type: String,
    pub is_online: bool,
}

/**
 * Represents the progress of a lap, including timing and sector information.
 */
#[derive(Clone, Debug, PartialEq)]
pub struct LapProgress {
    pub current_lap_time: i32,
    pub last_lap_time: i32,
    pub completed_laps: i32,
    pub is_valid: bool,
    pub sector_times: [Option<i32>; 3],
}

/**
 * Represents the environmental conditions of a lap, including track and weather information.
 */
#[derive(Clone, Debug, PartialEq)]
pub struct LapEnvironment {
    pub track_conditions: String,
    pub weather: String,
    pub grip_level: String,
    pub air_temperature: Option<f32>,
    pub track_temperature: Option<f32>,
    pub wind_speed: Option<f32>,
    pub wind_direction_radians: Option<f32>,
}

/**
 * Represents a single frame of telemetry data, including live telemetry, session identity, lap progress, and environmental conditions.
 */
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFrame {
    pub telemetry: LiveTelemetrySample,
    pub identity: SessionIdentity,
    pub progress: LapProgress,
    pub environment: LapEnvironment,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_and_wheel_constructors_preserve_components() {
        assert_eq!(
            Vector3d::new(1.0, 2.0, 3.0),
            Vector3d {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            }
        );
        assert_eq!(
            WheelValues::new(1.0, 2.0, 3.0, 4.0),
            WheelValues {
                front_left: 1.0,
                front_right: 2.0,
                rear_left: 3.0,
                rear_right: 4.0,
            }
        );
    }

    #[test]
    fn live_sample_conversion_keeps_only_stored_fields_and_identity() {
        let live: LiveTelemetrySample =
            serde_json::from_str(include_str!("fixtures/acc_live_sample.json")).unwrap();
        let expected_physics = live.physics.clone();
        let expected_status = live.session.game_status;
        let expected_position = live.session.normalized_track_position;
        let expected_rpm = live.static_info.max_rpm;
        let expected_timestamp = live.timestamp;

        let stored = live.into_stored("session-1".into(), "lap-1".into(), "timed".into());
        assert_eq!(stored.physics, expected_physics);
        assert_eq!(stored.session.game_status, expected_status);
        assert_eq!(stored.session.normalized_track_position, expected_position);
        assert_eq!(stored.static_info.max_rpm, expected_rpm);
        assert_eq!(stored.timestamp, expected_timestamp);
        assert_eq!(stored.session_id, "session-1");
        assert_eq!(stored.lap_id, "lap-1");
        assert_eq!(stored.lap_type, "timed");
    }

    #[test]
    fn telemetry_enums_deserialize_known_and_unknown_values() {
        assert_eq!(
            serde_json::from_str::<GameStatus>(r#""Live""#).unwrap(),
            GameStatus::Live
        );
        assert_eq!(
            serde_json::from_str::<GameStatus>(r#""FutureStatus""#).unwrap(),
            GameStatus::Unknown
        );
        assert_eq!(
            serde_json::from_str::<FlagType>(r#""Yellow Flag""#).unwrap(),
            FlagType::Yellow
        );
        assert_eq!(
            serde_json::from_str::<FlagType>(r#""Future Flag""#).unwrap(),
            FlagType::Unknown
        );
    }

    #[test]
    fn telemetry_capabilities_default_to_unsupported() {
        let capabilities = TelemetryCapabilities::default();

        assert!(!capabilities.sectors);
        assert!(!capabilities.world_coordinates);
        assert!(!capabilities.tyre_temperatures);
        assert!(!capabilities.assists);
        assert!(!capabilities.weather);
        assert!(!capabilities.fuel);
    }
}
