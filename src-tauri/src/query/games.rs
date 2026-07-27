use std::path::Path;

use rusqlite::{params, Connection};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::structs::{AppState, Game};

#[tauri::command]
pub fn get_all_games(state: State<'_, AppState>) -> Result<Vec<Game>, String> {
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
                version: row.get(5)?
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(games)
}

#[tauri::command]
pub fn update_game_location(
    state: State<'_, AppState>,
    game_id: String,
    location: String,
) -> Result<Game, String> {
    let location = location.trim();

    // if the location folder does not exist, return an error
    if !Path::new(location).is_dir() {
        return Err(format!("The selected game folder does not exist: {location}"));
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
    // open a folder selection dialog and return the selected folder path as a string
    let mut dialog = app.dialog().file().set_title("Select game folder");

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
