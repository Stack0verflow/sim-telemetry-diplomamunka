use rusqlite::Connection;

use super::tracks::get_track_by_abbreviation;
use crate::structs::{AppState, Track, TrackLayout};

pub fn get_all_track_layouts(state: &AppState) -> Result<Vec<TrackLayout>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, track_id, name, length, turns FROM track_layouts")
        .map_err(|e| e.to_string())?;

    let track_layouts = statement
        .query_map([], |row| {
            Ok(TrackLayout {
                id: row.get(0)?,
                track_id: row.get(1)?,
                name: row.get(2)?,
                length: row.get(3)?,
                turns: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(track_layouts)
}

pub fn get_track_layout_by_state(
    conn: &Connection,
    track_abbreviation: &String,
    layout_name: Option<String>,
) -> Result<TrackLayout, String> {
    let name = layout_name.unwrap_or("GP".to_string());

    let track: Track = get_track_by_abbreviation(conn, track_abbreviation)?;

    let mut statement = conn
        .prepare("SELECT id, track_id, name, length, turns FROM track_layouts WHERE track_id = ?1 AND name = ?2")
        .map_err(|e| e.to_string())?;

    let layout = statement
        .query_row([track.id, name.to_string()], |row| {
            Ok(TrackLayout {
                id: row.get(0)?,
                track_id: row.get(1)?,
                name: row.get(2)?,
                length: row.get(3)?,
                turns: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(layout)
}

pub fn get_track_layout_by_id(conn: &Connection, layout_id: &str) -> Result<TrackLayout, String> {
    let mut statement = conn
        .prepare("SELECT id, track_id, name, length, turns FROM track_layouts WHERE id = ?1")
        .map_err(|e| e.to_string())?;

    let layout = statement
        .query_row([layout_id], |row| {
            Ok(TrackLayout {
                id: row.get(0)?,
                track_id: row.get(1)?,
                name: row.get(2)?,
                length: row.get(3)?,
                turns: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(layout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::state_with_connection as test_state;

    /**
     * Creates a database connection with the track layouts schema and some initial data.
     */
    fn track_layout_connection() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE tracks (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    abbreviation TEXT NOT NULL,
                    is_clockwise INTEGER NOT NULL
                );
                CREATE TABLE track_layouts (
                    id TEXT PRIMARY KEY,
                    track_id TEXT NOT NULL,
                    name TEXT NOT NULL,
                    length INTEGER NOT NULL,
                    turns INTEGER NOT NULL
                );
                INSERT INTO tracks VALUES ('track-1', 'Test Circuit', 'TC', 1);
                INSERT INTO track_layouts VALUES
                    ('layout-gp', 'track-1', 'GP', 5000, 15),
                    ('layout-short', 'track-1', 'Short', 3200, 10);",
            )
            .unwrap();
        connection
    }

    #[test]
    fn track_layout_queries_return_stored_layouts() {
        let state = test_state(track_layout_connection());

        let mut layouts = get_all_track_layouts(&state).unwrap();
        layouts.sort_by(|left, right| left.id.cmp(&right.id));

        assert_eq!(layouts.len(), 2);
        assert_eq!(layouts[0].id, "layout-gp");
        assert_eq!(layouts[0].track_id, "track-1");
        assert_eq!(layouts[0].name, "GP");
        assert_eq!(layouts[0].length, 5000);
        assert_eq!(layouts[0].turns, 15);

        let connection = state.db_connection.lock().unwrap();
        assert_eq!(
            get_track_layout_by_id(&connection, "layout-short")
                .unwrap()
                .name,
            "Short"
        );
    }

    #[test]
    fn track_layout_state_query_uses_default_and_explicit_names() {
        let connection = track_layout_connection();

        let default_layout =
            get_track_layout_by_state(&connection, &"TC".to_string(), None).unwrap();
        assert_eq!(default_layout.id, "layout-gp");

        let short_layout =
            get_track_layout_by_state(&connection, &"TC".to_string(), Some("Short".to_string()))
                .unwrap();
        assert_eq!(short_layout.id, "layout-short");
    }

    #[test]
    fn track_layout_queries_report_missing_rows_and_tables() {
        let connection = track_layout_connection();

        assert!(get_track_layout_by_id(&connection, "missing").is_err());
        assert!(get_track_layout_by_state(
            &connection,
            &"TC".to_string(),
            Some("Missing".to_string())
        )
        .is_err());
        assert!(get_track_layout_by_state(&connection, &"missing".to_string(), None).is_err());

        let missing_tables = Connection::open_in_memory().unwrap();

        assert!(get_track_layout_by_id(&missing_tables, "layout-gp").is_err());
        assert!(get_track_layout_by_state(&missing_tables, &"TC".to_string(), None).is_err());
        assert!(get_all_track_layouts(&test_state(missing_tables)).is_err());
    }

    #[test]
    fn track_layout_queries_report_invalid_column_types() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE track_layouts (
                    id INTEGER, track_id TEXT, name TEXT, length INTEGER, turns INTEGER
                 );
                 INSERT INTO track_layouts VALUES (1, 'track-1', 'GP', 5000, 15);",
            )
            .unwrap();
        let state = test_state(connection);

        assert!(get_all_track_layouts(&state).is_err());
        assert!(get_track_layout_by_id(&state.db_connection.lock().unwrap(), "1").is_err());
    }
}
