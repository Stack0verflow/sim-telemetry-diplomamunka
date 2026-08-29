export interface Lap {
    id: string;
    session_id: string;
    lap_number: number;
    lap_time: number; // milliseconds
    sector1_time: number; // milliseconds
    sector2_time: number; // milliseconds
    sector3_time: number; // milliseconds
    is_valid: boolean;
    setup_id?: string;
    track_conditions: string;
    weather: string;
    air_temperature: number;
    track_temperature: number;
    grip_level: string;
    rubber_level: number;
    wind_speed: number;
    wind_direction: string;
}
