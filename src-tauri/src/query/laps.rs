use rusqlite::{params, Connection};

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
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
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

pub fn get_valid_timed_laps_by_session_id(
    conn: &Connection,
    session_id: &str,
) -> Result<Vec<Lap>, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /**
     * Creates the `laps` table in the provided SQLite connection.
     */
    fn create_laps_table(connection: &Connection) {
        connection
            .execute_batch(
                "CREATE TABLE laps (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    lap_number INTEGER NOT NULL,
                    lap_time INTEGER NOT NULL,
                    sector1_time INTEGER NOT NULL,
                    sector2_time INTEGER NOT NULL,
                    sector3_time INTEGER NOT NULL,
                    is_valid INTEGER NOT NULL,
                    setup_id TEXT,
                    track_conditions TEXT NOT NULL,
                    weather TEXT NOT NULL,
                    air_temperature REAL NOT NULL,
                    track_temperature REAL NOT NULL,
                    grip_level TEXT NOT NULL,
                    rubber_level REAL NOT NULL,
                    wind_speed REAL NOT NULL,
                    wind_direction TEXT NOT NULL
                );",
            )
            .unwrap();
    }

    /**
     * Creates a `Lap` instance with the provided parameters.
     */
    fn make_lap(id: &str, session_id: &str, lap_number: i32, lap_time: i32, is_valid: bool) -> Lap {
        Lap {
            id: id.to_string(),
            session_id: session_id.to_string(),
            lap_number,
            lap_time,
            sector1_time: 30_001,
            sector2_time: 31_002,
            sector3_time: 32_003,
            is_valid,
            setup_id: Some("setup-1".to_string()),
            track_conditions: "dry".to_string(),
            weather: "clear".to_string(),
            air_temperature: 21.5,
            track_temperature: 31.5,
            grip_level: "optimum".to_string(),
            rubber_level: 0.75,
            wind_speed: 3.5,
            wind_direction: "north".to_string(),
        }
    }

    #[test]
    fn save_and_get_valid_timed_laps_filters_and_orders_results() {
        let connection = Connection::open_in_memory().unwrap();

        create_laps_table(&connection);
        save_laps(
            &connection,
            vec![
                make_lap("lap-2", "session-1", 2, 94_000, true),
                make_lap("invalid", "session-1", 3, 95_000, false),
                make_lap("untimed", "session-1", 4, 0, true),
                make_lap("other-session", "session-2", 1, 90_000, true),
                make_lap("lap-1", "session-1", 1, 93_000, true),
            ],
        )
        .unwrap();

        let laps = get_valid_timed_laps_by_session_id(&connection, "session-1").unwrap();

        assert_eq!(laps.len(), 2);
        assert_eq!(laps[0].id, "lap-1");
        assert_eq!(laps[1].id, "lap-2");
        assert_eq!(laps[0].session_id, "session-1");
        assert_eq!(laps[0].lap_number, 1);
        assert_eq!(laps[0].lap_time, 93_000);
        assert_eq!(laps[0].sector1_time, 30_001);
        assert_eq!(laps[0].sector2_time, 31_002);
        assert_eq!(laps[0].sector3_time, 32_003);
        assert!(laps[0].is_valid);
        assert_eq!(laps[0].setup_id.as_deref(), Some("setup-1"));
        assert_eq!(laps[0].track_conditions, "dry");
        assert_eq!(laps[0].weather, "clear");
        assert_eq!(laps[0].air_temperature, 21.5);
        assert_eq!(laps[0].track_temperature, 31.5);
        assert_eq!(laps[0].grip_level, "optimum");
        assert_eq!(laps[0].rubber_level, 0.75);
        assert_eq!(laps[0].wind_speed, 3.5);
        assert_eq!(laps[0].wind_direction, "north");
    }

    #[test]
    fn lap_queries_handle_empty_inputs_and_results() {
        let connection = Connection::open_in_memory().unwrap();

        create_laps_table(&connection);
        save_laps(&connection, Vec::new()).unwrap();

        assert!(get_valid_timed_laps_by_session_id(&connection, "missing")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn save_laps_reports_prepare_and_insert_errors() {
        let missing_table = Connection::open_in_memory().unwrap();

        assert!(save_laps(
            &missing_table,
            vec![make_lap("lap-1", "session-1", 1, 90_000, true)]
        )
        .is_err());

        let connection = Connection::open_in_memory().unwrap();
        create_laps_table(&connection);
        let duplicate = make_lap("duplicate", "session-1", 1, 90_000, true);

        assert!(save_laps(&connection, vec![duplicate.clone(), duplicate]).is_err());
    }

    #[test]
    fn get_valid_laps_reports_prepare_and_row_conversion_errors() {
        let missing_table = Connection::open_in_memory().unwrap();

        assert!(get_valid_timed_laps_by_session_id(&missing_table, "session-1").is_err());

        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE laps (
                    id INTEGER, session_id TEXT, lap_number INTEGER, lap_time INTEGER,
                    sector1_time INTEGER, sector2_time INTEGER, sector3_time INTEGER,
                    is_valid INTEGER, setup_id TEXT, track_conditions TEXT, weather TEXT,
                    air_temperature REAL, track_temperature REAL, grip_level TEXT,
                    rubber_level REAL, wind_speed REAL, wind_direction TEXT
                 );
                 INSERT INTO laps VALUES
                    (1, 'session-1', 1, 90000, 1, 2, 3, 1, NULL, 'dry', 'clear',
                     20.0, 30.0, 'optimum', 1.0, 0.0, 'north');",
            )
            .unwrap();

        assert!(get_valid_timed_laps_by_session_id(&connection, "session-1").is_err());
    }
}
