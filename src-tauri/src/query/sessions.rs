use rusqlite::Connection;
use tauri::State;

use crate::query;
use query::laps::save_laps;

use crate::structs::{AppState, Lap, Session};

#[tauri::command]
pub fn get_all_sessions(state: State<'_, AppState>) -> Result<Vec<Session>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, user_id, game_id, layout_id, car_id, status, length, session_type, is_online, started_at, ended_at, conditions, average_temperature, analysis_metrics, analysis_feedback FROM sessions")
        .map_err(|e| e.to_string())?;

    let mut sessions = statement
        .query_map([], |row| {
            Ok(Session {
                id: row.get(0)?,
                user_id: row.get(1)?,
                game_id: row.get(2)?,
                layout_id: row.get(3)?,
                car_id: row.get(4)?,
                status: row.get(5)?,
                length: row.get(6)?,
                session_type: row.get(7)?,
                is_online: row.get(8)?,
                started_at: row.get(9)?,
                ended_at: row.get(10)?,
                conditions: row.get(11)?,
                average_temperature: row.get(12)?,
                analysis_metrics: serde_json::from_str(&row.get::<_, String>(13)?)
                    .map_err(|e| rusqlite::Error::FromSqlConversionFailure(
                        13,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    ))?,
                analysis_feedback: serde_json::from_str(&row.get::<_, String>(14)?)
                    .map_err(|e| rusqlite::Error::FromSqlConversionFailure(
                        14,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    ))?,
                laps: vec![]
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    for session in &mut sessions {
        let laps = get_all_laps_for_session(&conn, session);

        if laps.is_ok() {
            session.laps = laps.unwrap();
        }
    }

    Ok(sessions)
}

fn get_all_laps_for_session(conn: &Connection, session: &Session) -> Result<Vec<Lap>, String> {
    let mut statement = conn
        .prepare("SELECT id, session_id, lap_number, lap_time, sector1_time, sector2_time, sector3_time, is_valid, setup_id, track_conditions, weather, air_temperature, track_temperature, grip_level, rubber_level, wind_speed, wind_direction FROM laps WHERE session_id = ?1")
        .map_err(|e| e.to_string())?;

    let laps = statement
        .query_map([session.id.as_str()], |row| {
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
                wind_direction: row.get(16)?
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(laps)
}

pub fn save_session(conn: &Connection, session: Session) -> Result<(), String> {
    let analysis_metrics = serde_json::to_string(&session.analysis_metrics)
        .map_err(|e| e.to_string())?;
    let analysis_feedback = serde_json::to_string(&session.analysis_feedback)
        .map_err(|e| e.to_string())?;

    let mut statement = conn
        .prepare(
            "INSERT INTO sessions (
                id,
                user_id,
                game_id,
                layout_id,
                car_id,
                status,
                length,
                session_type,
                is_online,
                started_at,
                ended_at,
                conditions,
                average_temperature,
                analysis_metrics,
                analysis_feedback
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
        )
        .map_err(|e| e.to_string())?;

    statement
        .execute((
            session.id,
            session.user_id,
            session.game_id,
            session.layout_id,
            session.car_id,
            session.status,
            session.length,
            session.session_type,
            i32::from(session.is_online),
            session.started_at,
            session.ended_at,
            session.conditions,
            session.average_temperature,
            analysis_metrics,
            analysis_feedback,
        ))
        .map_err(|e| e.to_string())?;

    save_laps(conn, session.laps)?;

    Ok(())
}
