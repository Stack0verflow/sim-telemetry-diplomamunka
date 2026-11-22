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

use super::super::model::{
    FlagType, GameStatus, LapEnvironment, LapProgress, LiveTelemetrySample, PhysicsData,
    SessionData, SessionIdentity, SourceFrame, StaticData, TelemetryCapabilities, TelemetrySource,
    TelemetrySourceDescriptor, TelemetrySourceError, Vector3d, WheelValues,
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
        update_sector_state_values(
            &mut self.last_sector_index,
            &mut self.sector_end_times,
            raw.graphics.current_sector_index,
            raw.graphics.last_sector_time,
        );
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
        normalize_acc_map(self.sector_end_times, raw)
    }
}

/** Normalizes the ACC telemetry map into a structured `SourceFrame`. */
fn normalize_acc_map(sector_end_times: [Option<i32>; 3], raw: ACCMap) -> SourceFrame {
    // calculate the individual sector times based on the recorded sector end times
    let [sector_one_time, sector_two_time, sector_three_time] =
        normalized_sector_times(sector_end_times, raw.graphics.last_time);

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
            car_coordinates: raw
                .graphics
                .car_coordinates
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

/** Updates the sector state values based on the current sector and last sector time. */
fn update_sector_state_values(
    last_sector_index: &mut Option<i32>,
    sector_end_times: &mut [Option<i32>; 3],
    current_sector: i32,
    last_sector_time: i32,
) {
    let Some(previous_sector) = *last_sector_index else {
        *last_sector_index = Some(current_sector);
        return;
    };

    if previous_sector != current_sector {
        if let Ok(index) = usize::try_from(previous_sector) {
            if index < sector_end_times.len() {
                sector_end_times[index] = Some(last_sector_time);
            }
        }
        *last_sector_index = Some(current_sector);
    }
}

/** Normalizes the sector times based on the last lap time. */
fn normalized_sector_times(
    sector_end_times: [Option<i32>; 3],
    last_lap_time: i32,
) -> [Option<i32>; 3] {
    let sector_one = sector_end_times[0].filter(|value| *value > 0);
    let sector_two = sector_end_times[1]
        .zip(sector_one)
        .map(|(boundary, first)| boundary - first)
        .filter(|value| *value > 0);
    let sector_three = sector_end_times[2].filter(|value| *value > 0).or_else(|| {
        sector_end_times[1]
            .map(|boundary| last_lap_time - boundary)
            .filter(|value| *value > 0)
    });

    [sector_one, sector_two, sector_three]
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
    use acc_shared_memory_rs::{
        datatypes::{CarDamage, ContactPoint, Vector3f as AccVector3f, Wheels},
        enums::{AccPenaltyType, AccSessionType},
        maps::{GraphicsMap, PhysicsMap, StaticsMap},
    };

    /** Returns a default `ACCMap` object for testing, which contains all available fields. */
    fn synthetic_acc_map() -> ACCMap {
        let zero_wheels = Wheels::zero();
        let zero_contact = ContactPoint::zero();
        let physics = PhysicsMap {
            packet_id: 1,
            gas: 0.75,
            brake: 0.2,
            clutch: 0.0,
            steer_angle: -0.15,
            gear: 4,
            rpm: 6_500,
            autoshifter_on: false,
            ignition_on: true,
            starter_engine_on: false,
            is_engine_running: true,
            speed_kmh: 183.5,
            velocity: AccVector3f::zero(),
            local_velocity: AccVector3f::zero(),
            local_angular_vel: AccVector3f::zero(),
            g_force: AccVector3f::zero(),
            heading: 0.4,
            pitch: 0.05,
            roll: -0.03,
            final_ff: 0.0,
            wheel_slip: zero_wheels,
            wheel_pressure: zero_wheels,
            wheel_angular_speed: zero_wheels,
            tyre_core_temp: Wheels::new(80.0, 81.0, 82.0, 83.0),
            suspension_travel: zero_wheels,
            brake_temp: zero_wheels,
            brake_pressure: zero_wheels,
            suspension_damage: zero_wheels,
            slip_ratio: zero_wheels,
            slip_angle: zero_wheels,
            pad_life: zero_wheels,
            disc_life: zero_wheels,
            front_brake_compound: 1,
            rear_brake_compound: 1,
            tyre_contact_point: zero_contact,
            tyre_contact_normal: zero_contact,
            tyre_contact_heading: zero_contact,
            fuel: 42.5,
            tc: 0.0,
            abs: 0.0,
            pit_limiter_on: false,
            turbo_boost: 0.0,
            air_temp: 24.0,
            road_temp: 31.0,
            water_temp: 90.0,
            car_damage: CarDamage::none(),
            is_ai_controlled: false,
            brake_bias: 56.5,
            kerb_vibration: 0.0,
            slip_vibration: 0.0,
            g_vibration: 0.0,
            abs_vibration: 0.0,
        };
        let graphics = GraphicsMap {
            packet_id: 2,
            status: AccStatus::Live,
            session_type: AccSessionType::Race,
            session_index: 0,
            current_time_str: "00:45.000".into(),
            last_time_str: "01:34.000".into(),
            best_time_str: "01:33.500".into(),
            last_sector_time_str: "00:32.000".into(),
            completed_lap: 3,
            position: 5,
            current_time: 45_000,
            last_time: 94_000,
            best_time: 93_500,
            last_sector_time: 32_000,
            number_of_laps: 20,
            delta_lap_time_str: "+00:00.250".into(),
            estimated_lap_time_str: "01:34.250".into(),
            delta_lap_time: 250,
            estimated_lap_time: 94_250,
            is_delta_positive: true,
            is_valid_lap: true,
            fuel_estimated_laps: 12.5,
            distance_traveled: 2_500.0,
            normalized_car_position: 0.5,
            session_time_left: 1_800.0,
            current_sector_index: 2,
            is_in_pit: false,
            is_in_pit_lane: false,
            ideal_line_on: false,
            mandatory_pit_done: false,
            missing_mandatory_pits: 1,
            penalty_time: 0.0,
            penalty: AccPenaltyType::None,
            flag: AccFlagType::YellowFlag,
            car_coordinates: vec![AccVector3f::new(10.0, 20.0, 30.0)],
            car_id: vec![7],
            player_car_id: 7,
            active_cars: 24,
            wind_speed: 3.5,
            wind_direction: 0.75,
            rain_intensity: AccRainIntensity::LightRain,
            rain_intensity_in_10min: AccRainIntensity::MediumRain,
            rain_intensity_in_30min: AccRainIntensity::HeavyRain,
            track_grip_status: AccTrackGripStatus::Fast,
            track_status: "green".into(),
            clock: 12.0,
            tc_level: 4,
            tc_cut_level: 2,
            engine_map: 3,
            abs_level: 5,
            wiper_stage: 1,
            driver_stint_total_time_left: 2_000,
            driver_stint_time_left: 1_000,
            rain_tyres: true,
            rain_light: true,
            flashing_light: false,
            light_stage: 2,
            direction_light_left: false,
            direction_light_right: false,
            tyre_compound: "Wet".into(),
            is_setup_menu_visible: false,
            main_display_index: 0,
            secondary_display_index: 0,
            fuel_per_lap: 3.0,
            used_fuel: 9.0,
            exhaust_temp: 500.0,
            gap_ahead: 500,
            gap_behind: 750,
            global_yellow: true,
            global_yellow_s1: false,
            global_yellow_s2: true,
            global_yellow_s3: false,
            global_white: false,
            global_green: false,
            global_chequered: false,
            global_red: false,
            mfd_tyre_set: 1,
            mfd_fuel_to_add: 0.0,
            mfd_tyre_pressure: zero_wheels,
            current_tyre_set: 1,
            strategy_tyre_set: 2,
        };
        let statics = StaticsMap {
            sm_version: "1.0".into(),
            ac_version: "1.10".into(),
            number_of_sessions: 3,
            num_cars: 24,
            track: "spa".into(),
            sector_count: 3,
            player_name: "Test".into(),
            player_surname: "Driver".into(),
            player_nick: "TD".into(),
            car_model: "ferrari_296_gt3".into(),
            max_rpm: 8_500,
            max_fuel: 120.0,
            penalty_enabled: true,
            aid_fuel_rate: 1.0,
            aid_tyre_rate: 1.0,
            aid_mechanical_damage: 1.0,
            aid_stability: 0.0,
            aid_auto_clutch: true,
            pit_window_start: 0,
            pit_window_end: 0,
            is_online: true,
            dry_tyres_name: "Dry".into(),
            wet_tyres_name: "Wet".into(),
        };

        ACCMap::new(physics, graphics, statics)
    }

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

    #[test]
    fn acc_sector_transitions_produce_individual_sector_times() {
        let mut last_sector = None;
        let mut boundaries = [None; 3];

        update_sector_state_values(&mut last_sector, &mut boundaries, 0, 0);
        update_sector_state_values(&mut last_sector, &mut boundaries, 1, 30000);
        update_sector_state_values(&mut last_sector, &mut boundaries, 2, 62000);
        assert_eq!(boundaries, [Some(30000), Some(62000), None]);
        assert_eq!(
            normalized_sector_times(boundaries, 94000),
            [Some(30000), Some(32000), Some(32000)]
        );

        update_sector_state_values(&mut last_sector, &mut boundaries, 8, 94000);
        update_sector_state_values(&mut last_sector, &mut boundaries, -1, 95000);
        assert_eq!(boundaries, [Some(30000), Some(62000), Some(94000)]);
        assert_eq!(
            normalized_sector_times([Some(0), Some(20000), Some(-1)], 19000),
            [None, None, None]
        );
    }

    #[test]
    fn acc_snapshot_is_normalized_into_the_complete_game_neutral_frame() {
        let frame = normalize_acc_map([Some(30_000), Some(62_000), None], synthetic_acc_map());

        assert_eq!(frame.identity.game_abbreviation, "ACC");
        assert_eq!(frame.identity.track_abbreviation, "spa");
        assert_eq!(frame.identity.layout_name, "GP");
        assert_eq!(frame.identity.car_id, "ferrari_296_gt3");
        assert_eq!(frame.identity.session_type, "race");
        assert!(frame.identity.is_online);

        assert_eq!(frame.progress.current_lap_time, 45000);
        assert_eq!(frame.progress.last_lap_time, 94000);
        assert_eq!(frame.progress.completed_laps, 3);
        assert!(frame.progress.is_valid);
        assert_eq!(
            frame.progress.sector_times,
            [Some(30000), Some(32000), Some(32000)]
        );

        assert_eq!(frame.telemetry.physics.throttle, 0.75);
        assert_eq!(frame.telemetry.physics.brake, 0.2);
        assert_eq!(frame.telemetry.physics.fuel, Some(42.5));
        assert_eq!(frame.telemetry.physics.gear, Some(3));
        assert_eq!(frame.telemetry.physics.rpm, Some(6_500));
        assert_eq!(frame.telemetry.physics.engine_map, Some(4));
        assert_eq!(
            frame.telemetry.physics.tyre_temps,
            Some(WheelValues::new(80.0, 81.0, 82.0, 83.0))
        );
        assert_eq!(frame.telemetry.session.game_status, GameStatus::Live);
        assert_eq!(frame.telemetry.session.flag_type, Some(FlagType::Yellow));
        assert_eq!(frame.telemetry.session.current_sector, Some(2));
        assert_eq!(frame.telemetry.session.active_cars, Some(24));
        assert_eq!(
            frame.telemetry.session.car_coordinates,
            Some(Vector3d::new(10.0, 20.0, 30.0))
        );
        assert_eq!(frame.telemetry.static_info.max_rpm, Some(8_500));
        assert_eq!(frame.telemetry.static_info.max_fuel, Some(120.0));

        assert_eq!(frame.environment.track_conditions, "wet");
        assert_eq!(frame.environment.weather, "Light Rain");
        assert_eq!(frame.environment.grip_level, "medium");
        assert_eq!(frame.environment.air_temperature, Some(24.0));
        assert_eq!(frame.environment.track_temperature, Some(31.0));
    }
}
