use acc_shared_memory_rs::datatypes::Vector3f;
use acc_shared_memory_rs::ACCMap;

use crate::structs;
use structs::{
    CleanedPhysicsData, CleanedSessionData, CleanedStaticData, CleanedTelemetryData, PhysicsData,
    SessionData, StaticData, TelemetryData,
};

pub fn convert_raw_acc_data_to_telemetry_data(raw: ACCMap) -> TelemetryData {
    return TelemetryData {
        physics: PhysicsData {
            throttle: raw.physics.gas,
            brake: raw.physics.brake,
            fuel: raw.physics.fuel,
            gear: raw.physics.gear - 1,
            rpm: raw.physics.rpm,
            steering_angle: raw.physics.steer_angle,
            speed: raw.physics.speed_kmh,
            tyre_temps: raw.physics.tyre_core_temp,
            tc_level: raw.graphics.tc_level,
            tc_cut_level: raw.graphics.tc_cut_level,
            engine_map: raw.graphics.engine_map + 1,
            abs_level: raw.graphics.abs_level,
            heading: raw.physics.heading,
            pitch: raw.physics.pitch,
            roll: raw.physics.roll,
            is_pit_limiter_on: raw.physics.pit_limiter_on,
            air_temp: raw.physics.air_temp,
            road_temp: raw.physics.road_temp,
            brake_bias: raw.physics.brake_bias,
            is_ignition_on: raw.physics.ignition_on,
            is_starter_engine_on: raw.physics.starter_engine_on,
            is_engine_running: raw.physics.is_engine_running,
        },
        session: SessionData {
            game_status: raw.graphics.status.to_string(),
            session_type: raw.graphics.session_type.to_string(),
            current_lap_time: raw.graphics.current_time,
            is_valid_lap: raw.graphics.is_valid_lap,
            delta_lap_time: raw.graphics.delta_lap_time,
            last_lap_time: raw.graphics.last_time,
            best_lap_time: raw.graphics.best_time,
            completed_laps: raw.graphics.completed_lap,
            session_time_left: raw.graphics.session_time_left,
            is_pitting: raw.graphics.is_in_pit,
            is_in_pit_lane: raw.graphics.is_in_pit_lane,
            current_sector: raw.graphics.current_sector_index,
            last_sector_time: raw.graphics.last_sector_time,
            tyre_compound: raw.graphics.tyre_compound,
            normalized_track_position: raw.graphics.normalized_car_position,
            active_cars: raw.graphics.active_cars,
            position: raw.graphics.position,
            car_coordinates: raw.graphics.car_coordinates.first().map(|pos| Vector3f {
                x: pos.x,
                y: pos.y,
                z: pos.z,
            }),
            flag_type: raw.graphics.flag.to_string(),
            wind_speed: raw.graphics.wind_speed,
            wind_direction: raw.graphics.wind_direction,
            fuel_estimated_laps: raw.graphics.fuel_estimated_laps,
            track_grip: raw.graphics.track_grip_status.to_string(),
            rain_intensity: raw.graphics.rain_intensity.to_string(),
        },
        static_info: StaticData {
            game_name: "ACC".to_string(),
            car_model: raw.statics.car_model,
            track_name: raw.statics.track,
            max_rpm: raw.statics.max_rpm,
            max_fuel: raw.statics.max_fuel,
            is_online: raw.statics.is_online,
        },
        timestamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64,
    };
}

pub fn convert_acc_telemetry_data_to_cleaned_telemetry_data(telemetry: TelemetryData) -> CleanedTelemetryData {
    return CleanedTelemetryData {
        physics: CleanedPhysicsData {
            throttle: telemetry.physics.throttle,
            brake: telemetry.physics.brake,
            fuel: telemetry.physics.fuel,
            gear: telemetry.physics.gear,
            rpm: telemetry.physics.rpm,
            steering_angle: telemetry.physics.steering_angle,
            speed: telemetry.physics.speed,
            tyre_temps: telemetry.physics.tyre_temps,
            tc_level: telemetry.physics.tc_level,
            tc_cut_level: telemetry.physics.tc_cut_level,
            engine_map: telemetry.physics.engine_map,
            abs_level: telemetry.physics.abs_level,
            heading: telemetry.physics.heading,
            pitch: telemetry.physics.pitch,
            roll: telemetry.physics.roll,
            is_pit_limiter_on: telemetry.physics.is_pit_limiter_on,
            air_temp: telemetry.physics.air_temp,
            road_temp: telemetry.physics.road_temp,
            brake_bias: telemetry.physics.brake_bias,
            is_ignition_on: telemetry.physics.is_ignition_on,
            is_starter_engine_on: telemetry.physics.is_starter_engine_on,
            is_engine_running: telemetry.physics.is_engine_running,
        },
        session: CleanedSessionData {
            game_status: telemetry.session.game_status,
            is_pitting: telemetry.session.is_pitting,
            is_in_pit_lane: telemetry.session.is_in_pit_lane,
            current_sector: telemetry.session.current_sector,
            tyre_compound: telemetry.session.tyre_compound,
            normalized_track_position: telemetry.session.normalized_track_position,
            active_cars: telemetry.session.active_cars,
            position: telemetry.session.position,
            car_coordinates: telemetry.session.car_coordinates,
            flag_type: telemetry.session.flag_type,
            wind_speed: telemetry.session.wind_speed,
            wind_direction: telemetry.session.wind_direction,
            fuel_estimated_laps: telemetry.session.fuel_estimated_laps,
            track_grip: telemetry.session.track_grip,
            rain_intensity: telemetry.session.rain_intensity,
        },
        static_info: CleanedStaticData {
            max_rpm: telemetry.static_info.max_rpm,
            max_fuel: telemetry.static_info.max_fuel,
        },
        timestamp: telemetry.timestamp,
        session_id: String::new(),
        lap_id: String::new(),
        lap_type: "timed".to_string(),
    };
}
