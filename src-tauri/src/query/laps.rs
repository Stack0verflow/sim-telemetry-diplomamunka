use rusqlite::{Connection, params};

use crate::structs::Lap;

pub fn save_laps(conn: &Connection, laps: Vec<Lap>) -> Result<(), String> {
    let mut statement = conn
        .prepare(
            "INSERT INTO laps (
                id,
                session_id,
                lap_number,
                lap_time,
                sector1_time,
                sector2_time,
                sector3_time,
                is_valid,
                setup_id,
                track_conditions,
                weather,
                air_temperature,
                track_temperature,
                grip_level,
                rubber_level,
                wind_speed,
                wind_direction
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)"
        )
        .map_err(|e| e.to_string())?;

    for lap in laps {
        statement
            .execute(params![
                lap.id,
                lap.session_id,
                lap.lap_number,
                lap.lap_time,
                lap.sector1_time,
                lap.sector2_time,
                lap.sector3_time,
                i32::from(lap.is_valid),
                lap.setup_id,
                lap.track_conditions,
                lap.weather,
                lap.air_temperature,
                lap.track_temperature,
                lap.grip_level,
                lap.rubber_level,
                lap.wind_speed,
                lap.wind_direction,
            ])
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

pub fn get_valid_timed_laps_by_session_id(conn: &Connection, session_id: &str) -> Result<Vec<Lap>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, session_id, lap_number, lap_time, sector1_time, sector2_time,
                sector3_time, is_valid, setup_id, track_conditions, weather,
                air_temperature, track_temperature, grip_level, rubber_level,
                wind_speed, wind_direction
            FROM laps
            WHERE session_id = ?1 AND is_valid = 1 AND lap_time > 0
            ORDER BY lap_number ASC",
        )
        .map_err(|error| error.to_string())?;

    let laps = statement
        .query_map([session_id], |row| {
            Ok(Lap {
                id: row.get(0)?,
                session_id: row.get(1)?,
                lap_number: row.get(2)?,
                lap_time: row.get(3)?,
                sector1_time: row.get(4)?,
                sector2_time: row.get(5)?,
                sector3_time: row.get(6)?,
                is_valid: row.get(7)?,
                setup_id: row.get(8)?,
                track_conditions: row.get(9)?,
                weather: row.get(10)?,
                air_temperature: row.get(11)?,
                track_temperature: row.get(12)?,
                grip_level: row.get(13)?,
                rubber_level: row.get(14)?,
                wind_speed: row.get(15)?,
                wind_direction: row.get(16)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    Ok(laps)
}
