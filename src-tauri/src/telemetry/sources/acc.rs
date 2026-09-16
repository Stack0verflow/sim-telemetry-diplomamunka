/**
 * Provides a telemetry source implementation for the game Assetto Corsa Competizione (ACC) using ACC shared memory.
 * This module defines the `AccTelemetrySource` struct and implements the `TelemetrySource` trait for it, allowing
 * the collection and normalization of telemetry data from ACC shared memory.
 */

use std::time::{SystemTime, UNIX_EPOCH};

use acc_shared_memory_rs::{
    enums::{AccFlagType, AccRainIntensity, AccStatus, AccTrackGripStatus},
    ACCMap, ACCSharedMemory,
};

use crate::query::tracks::normalize_track_abbreviation;

use super::super::{
    model::{
        FlagType, GameStatus, LapEnvironment, LapProgress, LiveTelemetrySample, PhysicsData,
        SessionData, SessionIdentity, SourceFrame, StaticData, TelemetryCapabilities,
        TelemetrySource, TelemetrySourceDescriptor, TelemetrySourceError, Vector3d, WheelValues
    }
};

pub const DESCRIPTOR: TelemetrySourceDescriptor = TelemetrySourceDescriptor {
    game_abbreviation: "ACC",
    process_names: &["acc.exe", "AC2.exe", "AC2-Win64-Shipping.exe"],
    connect,
};

/**
 * Represents the telemetry source for ACC using shared memory.
 * These fields contain the connection and the ACC-specific history needed between telemetry reads.
 *
 * `sector_end_times` track the last recorded times for each sector completion, which is needed because
 * ACC only provides the last sector time after the sector is completed, so we need to keep track of it separately.
 */
pub struct AccTelemetrySource {
    memory: ACCSharedMemory,
    last_sector_index: Option<i32>,
    sector_end_times: [Option<i32>; 3],
    last_completed_laps: Option<i32>,
}

/**
 * Connects to the ACC shared memory and returns a boxed `TelemetrySource` if successful.
 *
 * # Returns
 * `Box<dyn TelemetrySource>` if the connection is successful, or a `TelemetrySourceError` if it fails.
 */
fn connect() -> Result<Box<dyn TelemetrySource>, TelemetrySourceError> {
    ACCSharedMemory::new()
        .map(|memory| {
            Box::new(AccTelemetrySource {
                memory,
                last_sector_index: None,
                sector_end_times: [None, None, None],
                last_completed_laps: None,
            }) as Box<dyn TelemetrySource>
        })
        .map_err(|e| {
            TelemetrySourceError::unavailable(format!(
                "Failed to connect to ACC Shared Memory: {e}"
            ))
        })
}

/**
 * Implementation of the `TelemetrySource` trait for the ACC telemetry source.
 */
impl TelemetrySource for AccTelemetrySource {
    /**
     * Returns the game abbreviation for the ACC telemetry source.
     */
    fn game_abbreviation(&self) -> &'static str {
        DESCRIPTOR.game_abbreviation
    }

    /**
     * Returns the capabilities of the ACC telemetry source.
     */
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

    /**
     * Polls the ACC telemetry source for the latest data and returns a normalized `SourceFrame`.
     *
     * # Returns
     * `Some(SourceFrame)` if new telemetry data is available, `None` if no new data is available,
     * or a `TelemetrySourceError` if an error occurs while reading the shared memory.
     */
    fn poll(&mut self) -> Result<Option<SourceFrame>, TelemetrySourceError> {
        // read the shared memory for the latest ACC telemetry data
        let Some(raw) = self.memory.read_shared_memory().map_err(|e| {
            TelemetrySourceError::transient(format!("ACC Shared Memory read error: {e:?}"))
        })?
        else {
            return Ok(None);
        };

        // update the sector state based on the latest raw telemetry data and normalize it into a SourceFrame
        self.update_sector_state(&raw);
        let frame = self.normalize(raw);

        // if a lap has been completed, reset the sector end times and update the last sector index
        if self
            .last_completed_laps
            .is_some_and(|completed| frame.progress.completed_laps > completed)
        {
            self.sector_end_times = [None, None, None];
            self.last_sector_index = frame.telemetry.session.current_sector;
        }

        self.last_completed_laps = Some(frame.progress.completed_laps);

        Ok(Some(frame))
    }
}

/**
 * Further methods for handling ACC telemetry data.
 */
impl AccTelemetrySource {
    /**
     * Updates the sector state based on the latest raw telemetry data.
     *
     * # Arguments
     * * `raw` - A reference to the latest raw ACC telemetry data.
     */
    fn update_sector_state(&mut self, raw: &ACCMap) {
        // determine the current sector based on the raw telemetry data
        let current_sector = raw.graphics.current_sector_index;
        let Some(previous_sector) = self.last_sector_index else {
            self.last_sector_index = Some(current_sector);
            return;
        };

        // if the sector has changed since the last update, record the end time of the previous sector
        if previous_sector != current_sector {
            if let Ok(index) = usize::try_from(previous_sector) {
                if index < self.sector_end_times.len() {
                    self.sector_end_times[index] = Some(raw.graphics.last_sector_time);
                }
            }
            self.last_sector_index = Some(current_sector);
        }
    }

    /**
     * Normalizes the raw ACC telemetry data into a structured `SourceFrame`.
     *
     * # Arguments
     * * `raw` - A reference to the latest raw ACC telemetry data.
     *
     * # Returns
     * A `SourceFrame` containing the normalized telemetry data.
     */
    fn normalize(&self, raw: ACCMap) -> SourceFrame {
        // calculate the individual sector times based on the recorded sector end times
        let sector_one_time = self.sector_end_times[0].filter(|value| *value > 0);
        let sector_two_time = self.sector_end_times[1]
            .zip(sector_one_time)
            .map(|(boundary, first)| boundary - first)
            .filter(|value| *value > 0);
        let sector_three_time = self.sector_end_times[2]
            .filter(|value| *value > 0)
            .or_else(|| {
                self.sector_end_times[1]
                    .map(|boundary| raw.graphics.last_time - boundary)
                    .filter(|value| *value > 0)
            });

        let game_status = map_game_status(raw.graphics.status);
        let session_type = raw.graphics.session_type.to_string();
        let flag_type = map_flag(raw.graphics.flag);
        let track_grip = raw.graphics.track_grip_status.to_string();
        let rain_intensity = raw.graphics.rain_intensity.to_string();
        let car_id = raw.statics.car_model.clone();
        let track_abbreviation = raw.statics.track.clone();

        let telemetry = LiveTelemetrySample {
            physics: PhysicsData {
                throttle: raw.physics.gas,
                brake: raw.physics.brake,
                fuel: Some(raw.physics.fuel),
                gear: Some(raw.physics.gear - 1),
                rpm: Some(raw.physics.rpm),
                steering_angle: raw.physics.steer_angle,
                speed: raw.physics.speed_kmh,
                tyre_temps: Some(WheelValues::new(
                    raw.physics.tyre_core_temp.front_left,
                    raw.physics.tyre_core_temp.front_right,
                    raw.physics.tyre_core_temp.rear_left,
                    raw.physics.tyre_core_temp.rear_right,
                )),
                tc_level: Some(raw.graphics.tc_level),
                tc_cut_level: Some(raw.graphics.tc_cut_level),
                engine_map: Some(raw.graphics.engine_map + 1),
                abs_level: Some(raw.graphics.abs_level),
                heading: Some(raw.physics.heading),
                pitch: Some(raw.physics.pitch),
                roll: Some(raw.physics.roll),
                is_pit_limiter_on: Some(raw.physics.pit_limiter_on),
                air_temp: Some(raw.physics.air_temp),
                road_temp: Some(raw.physics.road_temp),
                brake_bias: Some(raw.physics.brake_bias),
                is_ignition_on: Some(raw.physics.ignition_on),
                is_starter_engine_on: Some(raw.physics.starter_engine_on),
                is_engine_running: Some(raw.physics.is_engine_running),
            },
            session: SessionData {
                game_status,
                session_type: session_type.clone(),
                current_lap_time: raw.graphics.current_time,
                is_valid_lap: raw.graphics.is_valid_lap,
                delta_lap_time: Some(raw.graphics.delta_lap_time),
                last_lap_time: raw.graphics.last_time,
                best_lap_time: Some(raw.graphics.best_time),
                completed_laps: raw.graphics.completed_lap,
                session_time_left: Some(raw.graphics.session_time_left),
                is_pitting: Some(raw.graphics.is_in_pit),
                is_in_pit_lane: Some(raw.graphics.is_in_pit_lane),
                current_sector: Some(raw.graphics.current_sector_index),
                last_sector_time: Some(raw.graphics.last_sector_time),
                tyre_compound: Some(raw.graphics.tyre_compound.clone()),
                normalized_track_position: raw.graphics.normalized_car_position,
                active_cars: Some(raw.graphics.active_cars),
                position: Some(raw.graphics.position),
                car_coordinates: raw.graphics.car_coordinates
                    .first()
                    .map(|position| Vector3d::new(position.x, position.y, position.z)),
                flag_type: Some(flag_type),
                wind_speed: Some(raw.graphics.wind_speed),
                wind_direction: Some(raw.graphics.wind_direction),
                fuel_estimated_laps: Some(raw.graphics.fuel_estimated_laps),
                track_grip: Some(track_grip),
                rain_intensity: Some(rain_intensity),
            },
            static_info: StaticData {
                game_name: DESCRIPTOR.game_abbreviation.to_string(),
                car_model: car_id.clone(),
                track_name: track_abbreviation.clone(),
                max_rpm: Some(raw.statics.max_rpm),
                max_fuel: Some(raw.statics.max_fuel),
                is_online: raw.statics.is_online,
            },
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        };

        SourceFrame {
            progress: LapProgress {
                current_lap_time: raw.graphics.current_time,
                last_lap_time: raw.graphics.last_time,
                completed_laps: raw.graphics.completed_lap,
                is_valid: raw.graphics.is_valid_lap,
                sector_times: [sector_one_time, sector_two_time, sector_three_time],
            },
            environment: LapEnvironment {
                track_conditions: map_conditions(raw.graphics.rain_intensity).to_string(),
                weather: map_weather(raw.graphics.rain_intensity),
                grip_level: map_grip(raw.graphics.track_grip_status).to_string(),
                air_temperature: Some(raw.physics.air_temp),
                track_temperature: Some(raw.physics.road_temp),
                wind_speed: Some(raw.graphics.wind_speed),
                wind_direction_radians: Some(raw.graphics.wind_direction),
            },
            identity: SessionIdentity {
                game_abbreviation: DESCRIPTOR.game_abbreviation.to_string(),
                track_abbreviation: track_abbreviation.clone(),
                layout_name: get_acc_layout_name(&track_abbreviation).to_string(),
                car_id,
                session_type: session_type.to_lowercase(),
                is_online: raw.statics.is_online,
            },
            telemetry,
        }
    }
}

/**
 * Maps the ACC game status to the corresponding `GameStatus` variant.
 */
fn map_game_status(status: AccStatus) -> GameStatus {
    match status {
        AccStatus::Off => GameStatus::Off,
        AccStatus::Replay => GameStatus::Replay,
        AccStatus::Live => GameStatus::Live,
        AccStatus::Pause => GameStatus::Pause,
    }
}

/**
 * Maps the ACC flag type to the corresponding `FlagType` variant.
 */
fn map_flag(flag: AccFlagType) -> FlagType {
    match flag {
        AccFlagType::NoFlag => FlagType::NoFlag,
        AccFlagType::BlueFlag => FlagType::Blue,
        AccFlagType::YellowFlag => FlagType::Yellow,
        AccFlagType::BlackFlag => FlagType::Black,
        AccFlagType::WhiteFlag => FlagType::White,
        AccFlagType::CheckeredFlag => FlagType::Checkered,
        AccFlagType::PenaltyFlag => FlagType::Penalty,
        AccFlagType::GreenFlag => FlagType::Green,
        AccFlagType::OrangeFlag => FlagType::Orange,
    }
}

/**
 * Maps the ACC rain intensity to a human-readable track condition string.
 */
fn map_conditions(rain: AccRainIntensity) -> &'static str {
    match rain {
        AccRainIntensity::NoRain => "dry",
        AccRainIntensity::Drizzle => "damp",
        _ => "wet",
    }
}

/**
 * Maps the ACC rain intensity to a human-readable weather string.
 */
fn map_weather(rain: AccRainIntensity) -> String {
    match rain {
        AccRainIntensity::NoRain => "Dry".to_string(),
        _ => rain.to_string(),
    }
}

/**
 * Maps the ACC track grip status to a human-readable grip string.
 */
fn map_grip(grip: AccTrackGripStatus) -> &'static str {
    match grip {
        AccTrackGripStatus::Green => "low",
        AccTrackGripStatus::Fast => "medium",
        AccTrackGripStatus::Optimum => "high",
        _ => "low",
    }
}

/**
 * Returns the human-readable layout name for the given ACC track abbreviation.
 * The default layout name is "GP".
 */
fn get_acc_layout_name(track_abbreviation: &str) -> &'static str {
    match normalize_track_abbreviation(track_abbreviation).as_str() {
        "nurburgring" | "nuerburgring" | "nürburgring" => "24H",
        "paul_ricard" => "Without Mistral",
        "snetterton" => "300",
        _ => "GP",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /**
     * Tests that ACC-specific track layouts are correctly resolved in the adapter.
     */
    fn acc_specific_layouts_are_resolved_in_the_adapter() {
        assert_eq!(get_acc_layout_name("nurburgring"), "24H");
        assert_eq!(get_acc_layout_name("nürburgring"), "24H");
        assert_eq!(get_acc_layout_name("Paul Ricard"), "Without Mistral");
        assert_eq!(get_acc_layout_name("snetterton"), "300");
        assert_eq!(get_acc_layout_name("monza"), "GP");
        assert_eq!(get_acc_layout_name("spa"), "GP");
    }

    #[test]
    /**
     * Tests that ACC track conditions are correctly normalized to human-readable condition strings.
     */
    fn acc_conditions_are_normalized() {
        assert_eq!(map_conditions(AccRainIntensity::NoRain), "dry");
        assert_eq!(map_conditions(AccRainIntensity::Drizzle), "damp");
        assert_eq!(map_conditions(AccRainIntensity::LightRain), "wet");
        assert_eq!(map_conditions(AccRainIntensity::MediumRain), "wet");
        assert_eq!(map_conditions(AccRainIntensity::HeavyRain), "wet");
        assert_eq!(map_conditions(AccRainIntensity::Thunderstorm), "wet");
    }

    #[test]
    /**
     * Tests that ACC weather conditions are correctly normalized to human-readable weather strings.
     */
    fn acc_weather_is_normalized() {
        assert_eq!(map_weather(AccRainIntensity::NoRain), "Dry");
        assert_eq!(map_weather(AccRainIntensity::Drizzle), "Drizzle");
        assert_eq!(map_weather(AccRainIntensity::LightRain), "Light Rain");
        assert_eq!(map_weather(AccRainIntensity::MediumRain), "Medium Rain");
        assert_eq!(map_weather(AccRainIntensity::HeavyRain), "Heavy Rain");
        assert_eq!(map_weather(AccRainIntensity::Thunderstorm), "Thunderstorm");
    }

    #[test]
    /**
     * Tests that ACC track grip statuses are correctly normalized to human-readable grip strings.
     */
    fn acc_grip_is_normalized() {
        assert_eq!(map_grip(AccTrackGripStatus::Green), "low");
        assert_eq!(map_grip(AccTrackGripStatus::Fast), "medium");
        assert_eq!(map_grip(AccTrackGripStatus::Optimum), "high");
        assert_eq!(map_grip(AccTrackGripStatus::Greasy), "low");
        assert_eq!(map_grip(AccTrackGripStatus::Damp), "low");
        assert_eq!(map_grip(AccTrackGripStatus::Wet), "low");
        assert_eq!(map_grip(AccTrackGripStatus::Flooded), "low");
    }

    #[test]
    /**
     * Tests that ACC game statuses are correctly mapped to the corresponding GameStatus enum values.
     */
    fn acc_game_statuses_are_mapped_exhaustively() {
        assert_eq!(map_game_status(AccStatus::Off), GameStatus::Off);
        assert_eq!(map_game_status(AccStatus::Replay), GameStatus::Replay);
        assert_eq!(map_game_status(AccStatus::Live), GameStatus::Live);
        assert_eq!(map_game_status(AccStatus::Pause), GameStatus::Pause);
    }

    #[test]
    /**
     * Tests that ACC flag types are correctly mapped to the corresponding FlagType enum values.
     */
    fn acc_flags_are_mapped_exhaustively() {
        assert_eq!(map_flag(AccFlagType::NoFlag), FlagType::NoFlag);
        assert_eq!(map_flag(AccFlagType::BlueFlag), FlagType::Blue);
        assert_eq!(map_flag(AccFlagType::YellowFlag), FlagType::Yellow);
        assert_eq!(map_flag(AccFlagType::BlackFlag), FlagType::Black);
        assert_eq!(map_flag(AccFlagType::WhiteFlag), FlagType::White);
        assert_eq!(map_flag(AccFlagType::CheckeredFlag), FlagType::Checkered);
        assert_eq!(map_flag(AccFlagType::PenaltyFlag), FlagType::Penalty);
        assert_eq!(map_flag(AccFlagType::GreenFlag), FlagType::Green);
        assert_eq!(map_flag(AccFlagType::OrangeFlag), FlagType::Orange);
    }
}
