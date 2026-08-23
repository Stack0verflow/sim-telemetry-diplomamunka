import { Lap } from './Lap';

export interface TyreTemperatures {
    front_left: number;
    front_right: number;
    rear_left: number;
    rear_right: number;
}

export interface CarCoordinates {
    x: number;
    y: number;
    z: number;
}

export interface PhysicsData {
    throttle: number; // -0.0 .. 1.0
    brake: number; // -0.0 .. 1.0
    fuel: number; // kg
    gear: number;
    rpm: number;
    steering_angle: number; // -1.0 .. 1.0
    speed: number; // kph
    tyre_temps: TyreTemperatures;
    tc_level: number;
    tc_cut_level: number;
    engine_map: number;
    abs_level: number;
    heading: number;
    pitch: number;
    roll: number;
    is_pit_limiter_on: boolean;
    air_temp: number;
    road_temp: number;
    brake_bias: number;
    is_ignition_on: boolean;
    is_starter_engine_on: boolean;
    is_engine_running: boolean;
}

export interface SessionData {
    game_status: string; // Off, Live, Pause, Replay
    session_type: string; // Practice, Qualifying, Race, Unknown, ...
    current_lap_time: number; // ms
    is_valid_lap: boolean;
    delta_lap_time: number; // ms
    last_lap_time: number; // ms
    best_lap_time: number; // ms
    completed_laps: number;
    session_time_left: number;
    is_pitting: boolean;
    is_in_pit_lane: boolean;
    current_sector: number; // index
    last_sector_time: number;
    tyre_compound: string;
    normalized_track_position: number; // 0.0 (start) .. 1.0 (finish)
    active_cars: number;
    position: number;
    car_coordinates?: CarCoordinates;
    flag_type: string; // no, green, blue, yellow, red, black, white, checkered, orange
    wind_speed: number; // m/s
    wind_direction: number; // radian
    fuel_estimated_laps: number;
    track_grip: string;
    rain_intensity: string;
}

export interface StaticData {
    game_name: string;
    car_model: string;
    track_name: string;
    max_rpm: number;
    max_fuel: number;
    is_online: boolean;
}

export interface Telemetry {
    physics: PhysicsData;
    session: SessionData;
    static_info: StaticData;
    timestamp: number;
}

export type CleanedPhysicsData = PhysicsData;

export interface CleanedSessionData {
    game_status: string;
    is_pitting: boolean;
    is_in_pit_lane: boolean;
    current_sector: number;
    tyre_compound: string;
    normalized_track_position: number;
    active_cars: number;
    position: number;
    car_coordinates?: CarCoordinates;
    flag_type: string;
    wind_speed: number;
    wind_direction: number;
    fuel_estimated_laps: number;
    track_grip: string;
    rain_intensity: string;
}

export interface CleanedStaticData {
    max_rpm: number;
    max_fuel: number;
}

export interface CleanedTelemetry {
    physics: CleanedPhysicsData;
    session: CleanedSessionData;
    static_info: CleanedStaticData;
    timestamp: number;
    session_id: string;
    lap_id: string;
    lap_type: 'out' | 'timed';
}

export interface LapTelemetryInput {
    lap: Lap;
    telemetry: CleanedTelemetry[];
}

export interface Sample {
    position: number;
    speed: number;
    brake: number;
    throttle: number;
}
