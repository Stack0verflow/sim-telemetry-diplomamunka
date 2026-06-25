use rusqlite::Connection;
use tauri::State;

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
