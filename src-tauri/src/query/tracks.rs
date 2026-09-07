use rusqlite::{params, Connection, Error};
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
