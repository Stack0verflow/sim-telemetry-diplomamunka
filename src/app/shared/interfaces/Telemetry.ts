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
    fuel: number | null; // kg
    gear: number | null;
    rpm: number | null;
    steering_angle: number; // -1.0 .. 1.0
    speed: number; // kph
    tyre_temps: TyreTemperatures | null;
    tc_level: number | null;
    tc_cut_level: number | null;
    engine_map: number | null;
    abs_level: number | null;
    heading: number | null;
    pitch: number | null;
    roll: number | null;
    is_pit_limiter_on: boolean | null;
    air_temp: number | null;
    road_temp: number | null;
    brake_bias: number | null;
    is_ignition_on: boolean | null;
    is_starter_engine_on: boolean | null;
    is_engine_running: boolean | null;
}

export interface SessionData {
    game_status: string; // Off, Live, Pause, Replay
    session_type: string; // Practice, Qualifying, Race, Unknown, ...
    current_lap_time: number; // ms
    is_valid_lap: boolean;
    delta_lap_time: number | null; // ms
    last_lap_time: number; // ms
    best_lap_time: number | null; // ms
    completed_laps: number;
    session_time_left: number | null;
    is_pitting: boolean | null;
    is_in_pit_lane: boolean | null;
    current_sector: number | null; // index
    last_sector_time: number | null;
    tyre_compound: string | null;
    normalized_track_position: number; // 0.0 (start) .. 1.0 (finish)
    active_cars: number | null;
    position: number | null;
    car_coordinates?: CarCoordinates | null;
    flag_type: string | null; // no, green, blue, yellow, red, black, white, checkered, orange
    wind_speed: number | null; // m/s
    wind_direction: number | null; // radian
    fuel_estimated_laps: number | null;
    track_grip: string | null;
    rain_intensity: string | null;
}

export interface StaticData {
    game_name: string;
    car_model: string;
    track_name: string;
    max_rpm: number | null;
    max_fuel: number | null;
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
    is_pitting: boolean | null;
    is_in_pit_lane: boolean | null;
    current_sector: number | null;
    tyre_compound: string | null;
    normalized_track_position: number;
    active_cars: number | null;
    position: number | null;
    car_coordinates?: CarCoordinates | null;
    flag_type: string | null;
    wind_speed: number | null;
    wind_direction: number | null;
    fuel_estimated_laps: number | null;
    track_grip: string | null;
    rain_intensity: string | null;
}

export interface CleanedStaticData {
    max_rpm: number | null;
    max_fuel: number | null;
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
