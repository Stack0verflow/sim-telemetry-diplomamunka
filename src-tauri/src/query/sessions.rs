use rusqlite::Connection;

use crate::query;
use query::laps::save_laps;

use crate::structs::Session;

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
