use rusqlite::{params, Connection};
use std::path::Path;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::structs::{AppState, Game};

pub fn get_all_games(state: &AppState) -> Result<Vec<Game>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, name, abbreviation, location, is_auto_detected, version FROM games")
        .map_err(|e| e.to_string())?;

    let games = statement
        .query_map([], |row| {
            Ok(Game {
                id: row.get(0)?,
                name: row.get(1)?,
                abbreviation: row.get(2)?,
                location: row.get(3)?,
                is_auto_detected: row.get(4)?,
                version: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(games)
}

pub fn update_game_location(
    state: &AppState,
    game_id: String,
    location: String,
) -> Result<Game, String> {
    let location = location.trim();

    // if the location folder does not exist, return an error
    if !Path::new(location).is_dir() {
        return Err(format!(
            "The selected game folder does not exist: {location}"
        ));
    }

    // update the game location in the database and set is_auto_detected to false
    let conn = state.db_connection.lock().unwrap();
    let updated_rows = conn
        .execute(
            "UPDATE games SET location = ?1, is_auto_detected = 0 WHERE id = ?2",
            params![location, game_id],
        )
        .map_err(|e| e.to_string())?;

    if updated_rows == 0 {
        return Err("The selected game could not be found".to_string());
    }

    // return the updated game object
    get_game_by_id(&conn, &game_id)
}

#[tauri::command]
pub async fn select_game_folder(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    select_folder_with_title(app, default_path, "Select game folder").await
}

#[tauri::command]
pub async fn select_folder(
    app: AppHandle,
    default_path: Option<String>,
    title: String,
) -> Result<Option<String>, String> {
    select_folder_with_title(app, default_path, &title).await
}

/** Opens the shared native folder picker with a caller-provided title. */
async fn select_folder_with_title(
    app: AppHandle,
    default_path: Option<String>,
    title: &str,
) -> Result<Option<String>, String> {
    // open a folder selection dialog and return the selected folder path as a string
    let mut dialog = app.dialog().file().set_title(title);

    // if a default path is provided and it exists, set it as the initial directory
    if let Some(default_path) = default_path.filter(|path| Path::new(path).is_dir()) {
        dialog = dialog.set_directory(default_path);
    }

    // open the folder picker dialog which blocks the current thread until the user selects a folder
    // return the selected folder path as a string, or None if the user cancels the dialog
    dialog
        .blocking_pick_folder()
        .map(|folder| {
            folder
                .into_path()
                .map(|path| path.to_string_lossy().to_string())
                .map_err(|error| error.to_string())
        })
        .transpose()
}

pub fn get_game_by_state(conn: &Connection, abbreviation: &String) -> Result<Game, String> {
    let mut statement = conn
        .prepare("SELECT id, name, abbreviation, location, is_auto_detected, version FROM games WHERE abbreviation = ?1")
        .map_err(|e| e.to_string())?;

    let game = statement
        .query_row([abbreviation], |row| {
            Ok(Game {
                id: row.get(0)?,
                name: row.get(1)?,
                abbreviation: row.get(2)?,
                location: row.get(3)?,
                is_auto_detected: row.get(4)?,
                version: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(game)
}

pub fn get_game_by_id(conn: &Connection, id: &String) -> Result<Game, String> {
    let mut statement = conn
        .prepare("SELECT id, name, abbreviation, location, is_auto_detected, version FROM games WHERE id = ?1")
        .map_err(|e| e.to_string())?;

    let game = statement
        .query_row([id], |row| {
            Ok(Game {
                id: row.get(0)?,
                name: row.get(1)?,
                abbreviation: row.get(2)?,
                location: row.get(3)?,
                is_auto_detected: row.get(4)?,
                version: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(game)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::query::test_support::state_with_connection as test_state;

    /**
     * Creates the `games` table in the provided SQLite connection.
     */
    fn create_games_table(connection: &Connection) {
        connection
            .execute_batch(
                "CREATE TABLE games (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    abbreviation TEXT NOT NULL,
                    location TEXT,
                    is_auto_detected INTEGER NOT NULL,
                    version TEXT
                );",
            )
            .unwrap();
    }

    /**
     * Creates an `AppState` with the given game inserted into an in-memory SQLite database.
     *
     * # Arguments
     * * `game` - A reference to the `Game` struct to be inserted into the in-memory database.
     *
     * # Returns
     * An `AppState` containing the in-memory database with the given game.
     */
    pub(crate) fn create_state_with_game(game: &Game) -> AppState {
        let connection = Connection::open_in_memory().unwrap();
        create_games_table(&connection);

        connection
            .execute(
                "INSERT INTO games
                    (id, name, abbreviation, location, is_auto_detected, version)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    game.id,
                    game.name,
                    game.abbreviation,
                    game.location,
                    game.is_auto_detected,
                    game.version,
                ],
            )
            .unwrap();

        test_state(connection)
    }

    /**
     * Creates a sample `Game` instance.
     */
    fn make_game() -> Game {
        Game {
            id: "game-1".to_string(),
            name: "Test Game".to_string(),
            abbreviation: "TG".to_string(),
            location: Some("old-location".to_string()),
            is_auto_detected: true,
            version: Some("1.2.3".to_string()),
        }
    }

    #[test]
    fn game_queries_return_the_stored_game() {
        let expected = make_game();
        let state = create_state_with_game(&expected);

        let games = get_all_games(&state).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, expected.id);
        assert_eq!(games[0].name, expected.name);
        assert_eq!(games[0].abbreviation, expected.abbreviation);
        assert_eq!(games[0].location, expected.location);
        assert!(games[0].is_auto_detected);
        assert_eq!(games[0].version, expected.version);

        let connection = state.db_connection.lock().unwrap();
        assert_eq!(
            get_game_by_id(&connection, &expected.id).unwrap().name,
            expected.name
        );
        assert_eq!(
            get_game_by_state(&connection, &expected.abbreviation)
                .unwrap()
                .id,
            expected.id
        );
    }

    #[test]
    fn game_queries_report_missing_rows_and_tables() {
        let expected = make_game();
        let state = create_state_with_game(&expected);
        let connection = state.db_connection.lock().unwrap();

        assert!(get_game_by_id(&connection, &"missing".to_string()).is_err());
        assert!(get_game_by_state(&connection, &"missing".to_string()).is_err());
        drop(connection);

        let missing_table = Connection::open_in_memory().unwrap();
        assert!(get_game_by_id(&missing_table, &expected.id).is_err());
        assert!(get_game_by_state(&missing_table, &expected.abbreviation).is_err());
        assert!(get_all_games(&test_state(missing_table)).is_err());
    }

    #[test]
    fn get_all_games_reports_invalid_column_types() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE games (
                    id INTEGER, name TEXT, abbreviation TEXT, location TEXT,
                    is_auto_detected INTEGER, version TEXT
                 );
                 INSERT INTO games VALUES (1, 'Game', 'G', NULL, 0, NULL);",
            )
            .unwrap();

        assert!(get_all_games(&test_state(connection)).is_err());
    }

    #[test]
    fn update_game_location_trims_and_saves_an_existing_directory() {
        let directory = std::env::temp_dir().join(format!(
            "sim-telemetry-game-query-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&directory).unwrap();

        let expected = make_game();
        let state = create_state_with_game(&expected);

        let updated =
            update_game_location(&state, expected.id, format!("  {}  ", directory.display()))
                .unwrap();

        assert_eq!(
            updated.location,
            Some(directory.to_string_lossy().into_owned())
        );
        assert!(!updated.is_auto_detected);

        // clean up the temporary directory after the test
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn update_game_location_reports_invalid_locations_and_unknown_games() {
        let missing_directory = std::env::temp_dir().join(format!(
            "sim-telemetry-missing-game-query-test-{}",
            uuid::Uuid::new_v4()
        ));

        let expected = make_game();
        let state = create_state_with_game(&expected);

        let error = update_game_location(
            &state,
            expected.id.clone(),
            missing_directory.to_string_lossy().into_owned(),
        )
        .unwrap_err();

        assert_eq!(
            error,
            format!(
                "The selected game folder does not exist: {}",
                missing_directory.display()
            )
        );

        let directory = std::env::temp_dir().join(format!(
            "sim-telemetry-game-query-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&directory).unwrap();

        let error = update_game_location(
            &state,
            "missing".to_string(),
            directory.to_string_lossy().into_owned(),
        )
        .unwrap_err();

        assert_eq!(error, "The selected game could not be found");

        let missing_table_state = test_state(Connection::open_in_memory().unwrap());

        assert!(update_game_location(
            &missing_table_state,
            expected.id,
            directory.to_string_lossy().into_owned(),
        )
        .is_err());

        // clean up the temporary directory after the test
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn game_queries_handle_empty_tables_and_invalid_rows() {
        let connection = Connection::open_in_memory().unwrap();
        create_games_table(&connection);

        assert!(get_all_games(&test_state(connection)).unwrap().is_empty());

        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE games (
            id INTEGER, name TEXT, abbreviation TEXT, location TEXT,
            is_auto_detected INTEGER, version TEXT
        ); INSERT INTO games VALUES (1, 'Game', 'G', NULL, 0, NULL);",
            )
            .unwrap();

        assert!(get_game_by_id(&connection, &"1".to_string()).is_err());
        assert!(get_game_by_state(&connection, &"G".to_string()).is_err());
    }
}
