use rusqlite::Connection;
use tauri::State;

use crate::structs::{AppState, Track};

#[tauri::command]
pub fn get_all_tracks(state: State<'_, AppState>) -> Result<Vec<Track>, String> {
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

pub fn get_track_by_abbreviation(conn: &Connection, abbreviation: &String) -> Result<Track, String> {
    let mut statement = conn
        .prepare("SELECT id, name, abbreviation, is_clockwise FROM tracks WHERE abbreviation = ?1")
        .map_err(|e| e.to_string())?;

    let track = statement
        .query_row([abbreviation], |row| {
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
