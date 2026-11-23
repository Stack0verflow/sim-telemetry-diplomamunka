use crate::telemetry::model::{
    LapEnvironment, LapProgress, LiveTelemetrySample, SessionIdentity, SourceFrame,
    TelemetryCapabilities, TelemetrySource, TelemetrySourceDescriptor, TelemetrySourceError,
    TelemetrySourceErrorKind,
};
use std::sync::atomic::{AtomicU8, Ordering};

/** The next connection should succeed. */
const NORMAL_CONNECTION: u8 = 0;
/** The next connection should return an error. */
const FAIL_NEXT_CONNECTION: u8 = 1;

/** Stores the current behavior globally for the next connection attempt, safely accross threads. */
static NEXT_CONNECTION: AtomicU8 = AtomicU8::new(NORMAL_CONNECTION);

pub const DESCRIPTOR: TelemetrySourceDescriptor = TelemetrySourceDescriptor {
    game_abbreviation: "ACC",
    process_names: &["sim-telemetry", "sim-telemetry.exe"],
    connect,
};

struct E2eTelemetrySource {
    frames: std::vec::IntoIter<SourceFrame>,
}

/** Connects to the E2E telemetry source and returns a boxed instance of it. */
fn connect() -> Result<Box<dyn TelemetrySource>, TelemetrySourceError> {
    // if the next connection is set to fail, return an error immediately
    if NEXT_CONNECTION.swap(NORMAL_CONNECTION, Ordering::SeqCst) == FAIL_NEXT_CONNECTION {
        return Err(TelemetrySourceError::new(
            TelemetrySourceErrorKind::Fatal,
            "Synthetic E2E telemetry connection failure",
        ));
    }

    Ok(Box::new(E2eTelemetrySource {
        frames: frames().into_iter(),
    }))
}

/** Makes the next synthetic source connection fail immediately. */
pub(crate) fn fail_next_connection() {
    NEXT_CONNECTION.store(FAIL_NEXT_CONNECTION, Ordering::SeqCst);
}

/** Restores the synthetic source to its normal deterministic behavior. */
pub(crate) fn reset_connection_behavior() {
    NEXT_CONNECTION.store(NORMAL_CONNECTION, Ordering::SeqCst);
}

impl TelemetrySource for E2eTelemetrySource {
    fn game_abbreviation(&self) -> &'static str {
        DESCRIPTOR.game_abbreviation
    }

    fn capabilities(&self) -> TelemetryCapabilities {
        TelemetryCapabilities {
            sectors: true,
            world_coordinates: true,
            tyre_temperatures: true,
            assists: true,
            weather: true,
            fuel: true,
        }
    }

    fn poll(&mut self) -> Result<Option<SourceFrame>, TelemetrySourceError> {
        Ok(self.frames.next())
    }
}

/** Returns a vector of source frames representing the E2E telemetry fixture. */
fn frames() -> Vec<SourceFrame> {
    [
        (0, 5000, 0, 0.10),
        (0, 100, 0, 0.01),
        (0, 45000, 0, 0.50),
        (1, 100, 90000, 0.01),
        (1, 44000, 90000, 0.49),
        (2, 100, 89000, 0.01),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (completed_laps, current_lap_time, last_lap_time, position))| {
            frame(
                index as u64,
                completed_laps,
                current_lap_time,
                last_lap_time,
                position,
            )
        },
    )
    .collect()
}

/** Returns a source frame representing a single telemetry sample. */
fn frame(
    index: u64,
    completed_laps: i32,
    current_lap_time: i32,
    last_lap_time: i32,
    position: f32,
) -> SourceFrame {
    let mut telemetry: LiveTelemetrySample =
        serde_json::from_str(include_str!("../fixtures/acc_live_sample.json"))
            .expect("the checked-in ACC live sample must be valid");

    // keep the timed-lap portion more than thirty minutes long without delaying
    // delivery so the production workout-duration check is exercised
    telemetry.timestamp = 1_800_000_000_000 + index * 1_000_000;
    telemetry.session.session_type = "Practice".to_string();
    telemetry.session.current_lap_time = current_lap_time;
    telemetry.session.last_lap_time = last_lap_time;
    telemetry.session.completed_laps = completed_laps;
    telemetry.session.normalized_track_position = position;
    telemetry.session.current_sector = Some(if position < 0.34 {
        0
    } else if position < 0.67 {
        1
    } else {
        2
    });
    telemetry.static_info.game_name = "ACC".to_string();
    telemetry.static_info.track_name = "Barcelona".to_string();
    telemetry.static_info.car_model = "amr_v12_vantage_gt3".to_string();
    telemetry.physics.speed = 172.0 + index as f32;
    telemetry.physics.rpm = Some(7200 + index as i32 * 50);

    SourceFrame {
        telemetry,
        identity: SessionIdentity {
            game_abbreviation: "ACC".to_string(),
            track_abbreviation: "Barcelona".to_string(),
            layout_name: "GP".to_string(),
            car_id: "amr_v12_vantage_gt3".to_string(),
            session_type: "Practice".to_string(),
            is_online: false,
        },
        progress: LapProgress {
            current_lap_time,
            last_lap_time,
            completed_laps,
            is_valid: true,
            sector_times: if completed_laps == 0 {
                [None, None, None]
            } else {
                [Some(29000), Some(30000), Some(last_lap_time - 59000)]
            },
        },
        environment: LapEnvironment {
            track_conditions: "dry".to_string(),
            weather: "clear".to_string(),
            grip_level: "optimal".to_string(),
            air_temperature: Some(24.0),
            track_temperature: Some(31.0),
            wind_speed: Some(2.5),
            wind_direction_radians: Some(0.0),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{connect, fail_next_connection, frames, reset_connection_behavior};
    use crate::telemetry::model::TelemetrySourceErrorKind;

    #[test]
    fn fixture_contains_two_complete_valid_laps() {
        let frames = frames();

        assert_eq!(frames.first().unwrap().progress.completed_laps, 0);
        assert_eq!(frames.last().unwrap().progress.completed_laps, 2);
        assert!(frames.iter().all(|frame| frame.progress.is_valid));
        assert!(frames
            .windows(2)
            .all(|pair| pair[0].telemetry.timestamp < pair[1].telemetry.timestamp));
        assert!(
            frames.last().unwrap().telemetry.timestamp
                - frames.first().unwrap().telemetry.timestamp
                > 30 * 60 * 1000
        );
    }

    #[test]
    fn configured_connection_failure_is_consumed_once() {
        reset_connection_behavior();
        fail_next_connection();

        let error = connect().err().unwrap();
        assert_eq!(error.kind, TelemetrySourceErrorKind::Fatal);
        assert_eq!(error.message, "Synthetic E2E telemetry connection failure");
        assert!(connect().is_ok());

        reset_connection_behavior();
    }
}
