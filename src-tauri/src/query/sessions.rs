use rusqlite::{params, Connection};
use std::collections::HashMap;
use tauri::State;

use crate::query;
use query::laps::save_laps;

use crate::structs::{AppState, Lap, Session};

const SESSION_COLUMNS: &str = "id, user_id, game_id, layout_id, car_id, status, length, session_type, is_online, started_at, ended_at, conditions, average_temperature, analysis_status, analysis_generated_at, reference_lap_id, analysis_metrics, analysis_feedback";

#[tauri::command]
pub fn get_all_sessions(state: State<'_, AppState>) -> Result<Vec<Session>, String> {
    let conn = state.db_connection.lock().unwrap();

    let sql = format!("SELECT {} FROM sessions", SESSION_COLUMNS);
    let mut statement = conn
        .prepare(&sql)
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
                analysis_status: row.get(13)?,
                analysis_generated_at: row.get(14)?,
                reference_lap_id: row.get(15)?,
                analysis_metrics: serde_json::from_str(&row.get::<_, String>(16)?).map_err(
                    |e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            16,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    },
                )?,
                analysis_feedback: serde_json::from_str(&row.get::<_, String>(17)?).map_err(
                    |e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            17,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    },
                )?,
                laps: vec![],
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

pub fn get_session_by_id(conn: &Connection, session_id: &str) -> Result<Session, String> {
    let sql = format!("SELECT {} FROM sessions WHERE id = ?1", SESSION_COLUMNS);
    let mut statement = conn
        .prepare(&sql)
        .map_err(|e| e.to_string())?;

    let mut session = statement
        .query_row([session_id], |row| {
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
                analysis_status: row.get(13)?,
                analysis_generated_at: row.get(14)?,
                reference_lap_id: row.get(15)?,
                analysis_metrics: serde_json::from_str(&row.get::<_, String>(16)?).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(16, rusqlite::types::Type::Text, Box::new(e))
                })?,
                analysis_feedback: serde_json::from_str(&row.get::<_, String>(17)?).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(17, rusqlite::types::Type::Text, Box::new(e))
                })?,
                laps: vec![],
            })
        })
        .map_err(|e| e.to_string())?;
    session.laps = get_all_laps_for_session(conn, &session)?;

    Ok(session)
}

pub fn update_analysis_status(conn: &Connection, session_id: &str, status: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE sessions SET analysis_status = ?1 WHERE id = ?2",
        (status, session_id),
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

pub(crate) fn is_session_analysis_completed(conn: &Connection, session_id: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT analysis_status = 'completed' FROM sessions WHERE id = ?1",
        [session_id],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

pub fn save_analysis_result(
    conn: &Connection,
    session_id: &str,
    reference_lap_id: Option<&str>,
    generated_at: &str,
    metrics: &[crate::structs::AnalysisMetrics],
    feedback: &[crate::structs::AnalysisFeedback],
) -> Result<(), String> {
    let metrics = serde_json::to_string(metrics)
        .map_err(|e| e.to_string())?;
    let feedback = serde_json::to_string(feedback)
        .map_err(|e| e.to_string())?;

    conn.execute(
        "UPDATE sessions SET analysis_status = 'completed', analysis_generated_at = ?1, reference_lap_id = ?2, analysis_metrics = ?3, analysis_feedback = ?4 WHERE id = ?5",
        (generated_at, reference_lap_id, metrics, feedback, session_id),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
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
                wind_direction: row.get(16)?,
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
                analysis_status,
                analysis_generated_at,
                reference_lap_id,
                analysis_metrics,
                analysis_feedback
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)"
        )
        .map_err(|e| e.to_string())?;

    statement
        .execute(params![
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
            session.analysis_status,
            session.analysis_generated_at,
            session.reference_lap_id,
            analysis_metrics,
            analysis_feedback,
        ])
        .map_err(|e| e.to_string())?;

    save_laps(conn, session.laps)?;

    Ok(())
}

pub fn has_newer_completed_session(conn: &Connection, game_id: &str, layout_id: &str, car_id: &str, ended_at: &str) -> Result<bool, String> {
    // restrict the check to the exact game/layout/car model group
    conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM sessions
            WHERE game_id = ?1 AND layout_id = ?2 AND car_id = ?3
            AND analysis_status = 'completed' AND ended_at > ?4
        )",
        params![game_id, layout_id, car_id, ended_at],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

pub fn get_training_session_headers(
    conn: &Connection,
    game_id: &str,
    layout_id: &str,
    car_id: &str,
    ended_at: &str,
    limit: i64
) -> Result<Vec<(String, String, String)>, String> {
    // return only completed sessions that existed by the target session's cutoff
    let mut statement = conn
        .prepare(
            "SELECT id, ended_at, conditions FROM sessions
            WHERE game_id = ?1 AND layout_id = ?2 AND car_id = ?3
            AND analysis_status = 'completed' AND ended_at <= ?4
            ORDER BY ended_at DESC LIMIT ?5",
        )
        .map_err(|e| e.to_string())?;

    let stored_sessions = statement
        .query_map(
            params![game_id, layout_id, car_id, ended_at, limit],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(stored_sessions)
}

// gets the number of existing sessions for each layout, filtered by game_id and car_class
// returns a HashMap where the key is the layout_id and the value is the count of sessions for that layout
pub fn get_layout_session_counts_by_game_and_car_class(conn: &Connection, game_id: &str, car_class: &str) -> Result<HashMap<String, i64>, String> {
    let mut statement = conn
        .prepare(
            "SELECT sessions.layout_id, COUNT(*)
            FROM sessions
            INNER JOIN cars ON cars.id = sessions.car_id
            WHERE sessions.game_id = ?1 AND cars.class = ?2
            GROUP BY sessions.layout_id",
        )
        .map_err(|error| error.to_string())?;

    let session_counts = statement
        .query_map(params![game_id, car_class], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(|error| error.to_string())?;

    Ok(session_counts)
}
