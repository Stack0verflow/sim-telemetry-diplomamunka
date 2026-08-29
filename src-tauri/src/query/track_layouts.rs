use rusqlite::Connection;
use tauri::State;

use crate::structs::{AppState, Track, TrackLayout};
use super::tracks::get_track_by_abbreviation;

#[tauri::command]
pub fn get_all_track_layouts(state: State<'_, AppState>) -> Result<Vec<TrackLayout>, String> {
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

pub fn get_track_layout_by_state(conn: &Connection, track_abbreviation: &String, layout_name: Option<String>) -> Result<TrackLayout, String> {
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
