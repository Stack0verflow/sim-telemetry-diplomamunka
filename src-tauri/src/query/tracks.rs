use rusqlite::{params, Connection, Error};

use crate::structs::{AppState, Track};

pub fn get_all_tracks(state: &AppState) -> Result<Vec<Track>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, name, abbreviation, is_clockwise FROM tracks")
        .map_err(|e| e.to_string())?;

    let tracks = statement
        .query_map([], |row| {
            Ok(Track {
                id: row.get(0)?,
                name: row.get(1)?,
                abbreviation: row.get(2)?,
                is_clockwise: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(tracks)
}

pub fn get_track_by_id(conn: &Connection, track_id: &String) -> Result<Track, String> {
    let mut statement = conn
        .prepare("SELECT id, name, abbreviation, is_clockwise FROM tracks WHERE id = ?1")
        .map_err(|e| e.to_string())?;

    let track = statement
        .query_row([track_id], |row| {
            Ok(Track {
                id: row.get(0)?,
                name: row.get(1)?,
                abbreviation: row.get(2)?,
                is_clockwise: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(track)
}

pub fn get_track_by_abbreviation(conn: &Connection, abbreviation: &String) -> Result<Track, String> {
    match query_track_by_abbreviation(conn, abbreviation) {
        Ok(track) => return Ok(track),
        Err(Error::QueryReturnedNoRows) => {}
        Err(e) => return Err(e.to_string()),
    }

    let normalized_abbreviation = normalize_track_abbreviation(abbreviation);
    let abbreviation_alias = track_abbreviation_alias(&normalized_abbreviation);
    let fallback_abbreviation = abbreviation_alias.unwrap_or(normalized_abbreviation.as_str());

    let mut statement = conn
        .prepare(
            "SELECT id, name, abbreviation, is_clockwise
            FROM tracks
            WHERE lower(replace(replace(abbreviation, ' ', '_'), '-', '_')) = ?1
                OR lower(replace(replace(name, ' ', '_'), '-', '_')) = ?1
                OR abbreviation = ?2",
        )
        .map_err(|e| e.to_string())?;

    let track = statement
        .query_row(params![normalized_abbreviation, fallback_abbreviation], |row| {
            Ok(Track {
                id: row.get(0)?,
                name: row.get(1)?,
                abbreviation: row.get(2)?,
                is_clockwise: row.get(3)?,
            })
        })
        .map_err(|e| match e {
            Error::QueryReturnedNoRows => format!(
                "No track found for abbreviation '{}'",
                abbreviation
            ),
            _ => e.to_string(),
        })?;

    Ok(track)
}

fn query_track_by_abbreviation(conn: &Connection, abbreviation: &String) -> rusqlite::Result<Track> {
    let mut statement = conn
        .prepare("SELECT id, name, abbreviation, is_clockwise FROM tracks WHERE abbreviation = ?1")?;

    statement.query_row([abbreviation], |row| {
        Ok(Track {
            id: row.get(0)?,
            name: row.get(1)?,
            abbreviation: row.get(2)?,
            is_clockwise: row.get(3)?,
        })
    })
}

fn track_abbreviation_alias(normalized_abbreviation: &str) -> Option<&'static str> {
    match normalized_abbreviation {
        "nurburgring" | "nuerburgring" | "nürburgring" => Some("Nürburgring"),
        _ => None,
    }
}

pub fn normalize_track_abbreviation(abbreviation: &str) -> String {
    abbreviation
        .trim()
        .to_lowercase()
        .replace([' ', '-'], "_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::state_with_connection as test_state;

    /**
     * Creates a database connection with the tracks schema and some initial data.
     */
    fn tracks_connection() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE tracks (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    abbreviation TEXT NOT NULL,
                    is_clockwise INTEGER NOT NULL
                );
                INSERT INTO tracks VALUES
                    ('silverstone', 'Silverstone', 'SIL', 1),
                    ('spa', 'Spa Francorchamps', 'SPA', 1),
                    ('red-bull-ring', 'Red Bull Ring', 'RED-BULL_RING', 1),
                    ('nurburgring', 'Nordschleife', 'Nürburgring', 1);",
            )
            .unwrap();
        connection
    }

    #[test]
    fn track_queries_return_stored_tracks() {
        let state = test_state(tracks_connection());

        let mut tracks = get_all_tracks(&state).unwrap();
        tracks.sort_by(|left, right| left.id.cmp(&right.id));

        assert_eq!(tracks.len(), 4);

        let silverstone = tracks
            .iter()
            .find(|track| track.id == "silverstone")
            .unwrap();

        assert_eq!(silverstone.name, "Silverstone");
        assert_eq!(silverstone.abbreviation, "SIL");
        assert!(silverstone.is_clockwise);

        let connection = state.db_connection.lock().unwrap();

        assert_eq!(
            get_track_by_id(&connection, &"spa".to_string())
                .unwrap()
                .name,
            "Spa Francorchamps"
        );
        assert_eq!(
            query_track_by_abbreviation(&connection, &"SIL".to_string())
                .unwrap()
                .id,
            "silverstone"
        );
    }

    #[test]
    fn track_abbreviation_query_supports_exact_normalized_name_and_alias_matches() {
        let connection = tracks_connection();

        assert_eq!(
            get_track_by_abbreviation(&connection, &"SIL".to_string())
                .unwrap()
                .id,
            "silverstone"
        );
        assert_eq!(
            get_track_by_abbreviation(&connection, &" spa-francorchamps ".to_string())
                .unwrap()
                .id,
            "spa"
        );
        assert_eq!(
            get_track_by_abbreviation(&connection, &"Red Bull-Ring".to_string())
                .unwrap()
                .id,
            "red-bull-ring"
        );
        assert_eq!(
            get_track_by_abbreviation(&connection, &"nurburgring".to_string())
                .unwrap()
                .id,
            "nurburgring"
        );
    }

    #[test]
    fn track_queries_report_missing_rows_and_tables() {
        let connection = tracks_connection();

        assert!(get_track_by_id(&connection, &"missing".to_string()).is_err());
        assert!(query_track_by_abbreviation(&connection, &"missing".to_string()).is_err());

        let error = get_track_by_abbreviation(&connection, &"missing".to_string()).unwrap_err();

        assert_eq!(error, "No track found for abbreviation 'missing'");

        let missing_table = Connection::open_in_memory().unwrap();

        assert!(get_track_by_id(&missing_table, &"spa".to_string()).is_err());
        assert!(get_track_by_abbreviation(&missing_table, &"SPA".to_string()).is_err());
        assert!(get_all_tracks(&test_state(missing_table)).is_err());
    }

    #[test]
    fn track_queries_report_invalid_column_types() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE tracks (
                    id INTEGER, name TEXT, abbreviation TEXT, is_clockwise INTEGER
                 );
                 INSERT INTO tracks VALUES (1, 'Track', 'TRK', 1);",
            )
            .unwrap();
        let state = test_state(connection);

        assert!(get_all_tracks(&state).is_err());
        assert!(get_track_by_id(&state.db_connection.lock().unwrap(), &"1".to_string()).is_err());
    }

    #[test]
    fn track_abbreviation_helpers_cover_aliases_and_normalization() {
        assert_eq!(
            track_abbreviation_alias("nurburgring"),
            Some("Nürburgring")
        );
        assert_eq!(
            track_abbreviation_alias("nuerburgring"),
            Some("Nürburgring")
        );
        assert_eq!(
            track_abbreviation_alias("nürburgring"),
            Some("Nürburgring")
        );
        assert_eq!(
            track_abbreviation_alias("spa"),
            None
        );
        assert_eq!(
            normalize_track_abbreviation("  Red Bull-Ring  "),
            "red_bull_ring"
        );
    }
}
