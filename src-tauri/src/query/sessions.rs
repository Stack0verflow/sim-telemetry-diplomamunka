use rusqlite::{params, Connection};
use std::collections::HashMap;

use crate::query;
use query::laps::save_laps;

use crate::structs::{AppState, Lap, Session};

const SESSION_COLUMNS: &str = "id, user_id, game_id, layout_id, car_id, status, length, session_type, is_online, started_at, ended_at, conditions, average_temperature, analysis_status, analysis_generated_at, reference_lap_id, analysis_metrics, analysis_feedback";

pub fn get_all_sessions(state: &AppState) -> Result<Vec<Session>, String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::{database_with_connection, make_lap, make_session, state_with_connection};
    use crate::structs::{AnalysisFeedback, AnalysisMetrics};

    /**
     * Creates an SQLite database connection with a session that has invalid analysis metrics.
     *
     * # Returns
     * An in-memory SQLite database connection with a session that has invalid analysis metrics.
     */
    fn database_with_invalid_metrics() -> Connection {
        let connection = database_with_connection();
        save_session(&connection, make_session("bad", "2026-01-03")).unwrap();
        connection.execute("UPDATE sessions SET analysis_metrics = 'not-json' WHERE id = 'bad'", []).unwrap();

        connection
    }

    /**
     * Creates an SQLite database connection with a session that has invalid analysis feedback.
     *
     * # Returns
     * An in-memory SQLite database connection with a session that has invalid analysis feedback.
     */
    fn database_with_invalid_feedback() -> Connection {
        let connection = database_with_connection();
        save_session(&connection, make_session("bad", "2026-01-03")).unwrap();
        connection.execute("UPDATE sessions SET analysis_feedback = 'invalid' WHERE id = 'bad'", []).unwrap();

        connection
    }

    #[test]
    fn session_round_trip_includes_laps_and_analysis_results() {
        let connection = database_with_connection();

        let mut stored = make_session("session-1", "2026-01-03");
        stored.laps.push(make_lap("lap-1", "session-1"));
        save_session(&connection, stored).unwrap();

        let found = get_session_by_id(&connection, "session-1").unwrap();
        assert_eq!(found.id, "session-1");
        assert_eq!(found.laps.len(), 1);
        assert_eq!(found.laps[0].id, "lap-1");
        assert_eq!(get_all_laps_for_session(&connection, &found).unwrap().len(), 1);

        let metrics = [AnalysisMetrics {
            metrics_type: "pace consistency".into(), value: 82, raw_value: None,
            unit: None, confidence: 0.9, sample_count: 3,
        }];
        let feedback = [AnalysisFeedback {
            feedback_type: "strength".into(), message: "Good pace".into(), corner: None,
            severity: None, confidence: 0.9, estimated_time_loss: None, evidence: None,
            supporting_lap_ids: vec![], track_position_start: None, track_position_end: None,
        }];

        save_analysis_result(&connection, "session-1", Some("lap-1"), "2026-01-04", &metrics, &feedback).unwrap();

        assert!(is_session_analysis_completed(&connection, "session-1").unwrap());

        let found = get_session_by_id(&connection, "session-1").unwrap();
        assert_eq!(found.reference_lap_id.as_deref(), Some("lap-1"));
        assert_eq!(found.analysis_generated_at.as_deref(), Some("2026-01-04"));
        assert_eq!(found.analysis_metrics[0].value, 82);
        assert_eq!(found.analysis_feedback[0].message, "Good pace");

        update_analysis_status(&connection, "session-1", "queued").unwrap();

        assert!(!is_session_analysis_completed(&connection, "session-1").unwrap());

        let all = get_all_sessions(&state_with_connection(connection)).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].laps.len(), 1);
        assert_eq!(all[0].analysis_status, "queued");
    }

    #[test]
    fn session_queries_filter_by_model_date_status_and_car_class() {
        let connection = database_with_connection();

        for (id, ended_at) in [("old", "2026-01-02"), ("middle", "2026-01-03"),
            ("new", "2026-01-04"), ("latest", "2026-01-05")] {
            save_session(&connection, make_session(id, ended_at)).unwrap();
        }

        let mut other_layout = make_session("other-layout", "2026-01-06");
        other_layout.layout_id = "layout-2".into();
        save_session(&connection, other_layout).unwrap();

        let mut other_car = make_session("other-car", "2026-01-06");
        other_car.car_id = "car-2".into();
        save_session(&connection, other_car).unwrap();

        update_analysis_status(&connection, "latest", "queued").unwrap();

        assert!(has_newer_completed_session(&connection, "game-1", "layout-1", "car-1", "2026-01-02").unwrap());
        assert!(!has_newer_completed_session(&connection, "game-1", "layout-1", "car-1", "2026-01-04").unwrap());
        assert!(!has_newer_completed_session(&connection, "other-game", "layout-1", "car-1", "2026-01-02").unwrap());

        let headers = get_training_session_headers(&connection, "game-1", "layout-1", "car-1", "2026-01-03", 2).unwrap();
        assert_eq!(headers.iter().map(|header| header.0.as_str()).collect::<Vec<_>>(), ["middle", "old"]);
        assert!(get_training_session_headers(&connection, "game-1", "layout-1", "car-1", "2026-01-01", 2).unwrap().is_empty());

        let counts = get_layout_session_counts_by_game_and_car_class(&connection, "game-1", "GT3").unwrap();
        assert_eq!(counts.get("layout-1"), Some(&4));
        assert_eq!(counts.get("layout-2"), Some(&1));
        assert!(get_layout_session_counts_by_game_and_car_class(&connection, "game-1", "unknown").unwrap().is_empty());
    }

    #[test]
    fn session_queries_report_missing_rows_tables_and_invalid_json() {
        let connection = database_with_connection();

        assert!(get_session_by_id(&connection, "missing").is_err());
        assert!(is_session_analysis_completed(&connection, "missing").is_err());

        save_session(&connection, make_session("session-1", "2026-01-03")).unwrap();
        connection.execute("UPDATE sessions SET analysis_metrics = 'not-json' WHERE id = 'session-1'", []).unwrap();

        assert!(get_session_by_id(&connection, "session-1").is_err());
        assert!(get_all_sessions(&state_with_connection(database_with_invalid_metrics())).is_err());

        let connection = database_with_connection();
        connection.execute_batch("DROP TABLE sessions; DROP TABLE laps;").unwrap();

        let sample = make_session("missing", "2026-01-03");
        assert!(get_session_by_id(&connection, "missing").is_err());
        assert!(save_session(&connection, sample.clone()).is_err());
        assert!(update_analysis_status(&connection, "missing", "queued").is_err());
        assert!(save_analysis_result(&connection, "missing", None, "now", &[], &[]).is_err());
        assert!(has_newer_completed_session(&connection, "game-1", "layout-1", "car-1", "now").is_err());
        assert!(get_training_session_headers(&connection, "game-1", "layout-1", "car-1", "now", 1).is_err());
        assert!(get_layout_session_counts_by_game_and_car_class(&connection, "game-1", "GT3").is_err());
        assert!(get_all_laps_for_session(&connection, &sample).is_err());
        assert!(get_all_sessions(&state_with_connection(connection)).is_err());
    }

    #[test]
    fn session_queries_handle_lap_load_errors_and_duplicate_inserts() {
        let connection = database_with_connection();
        save_session(&connection, make_session("session-1", "2026-01-03")).unwrap();

        assert!(save_session(&connection, make_session("session-1", "2026-01-03")).is_err());

        connection.execute_batch("DROP TABLE laps;").unwrap();

        assert!(get_session_by_id(&connection, "session-1").is_err());

        let all = get_all_sessions(&state_with_connection(connection)).unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].laps.is_empty());
    }

    #[test]
    fn session_queries_reject_invalid_feedback_and_lap_rows() {
        let connection = database_with_connection();
        save_session(&connection, make_session("session-1", "2026-01-03")).unwrap();
        connection.execute("UPDATE sessions SET analysis_feedback = 'invalid' WHERE id = 'session-1'", []).unwrap();

        assert!(get_session_by_id(&connection, "session-1").is_err());
        assert!(get_all_sessions(&state_with_connection(database_with_invalid_feedback())).is_err());

        let connection = database_with_connection();
        save_session(&connection, make_session("session-1", "2026-01-03")).unwrap();
        connection.execute_batch("INSERT INTO laps (id, session_id) VALUES ('bad-lap', 'session-1');").unwrap();

        let sample = make_session("session-1", "2026-01-03");
        assert!(get_all_laps_for_session(&connection, &sample).is_err());
        assert!(get_session_by_id(&connection, "session-1").is_err());

        let all = get_all_sessions(&state_with_connection(connection)).unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].laps.is_empty());
    }

    #[test]
    fn saving_a_session_reports_an_error_when_its_laps_cannot_be_saved() {
        let connection = database_with_connection();
        connection.execute_batch("DROP TABLE laps;").unwrap();

        let mut stored = make_session("session-1", "2026-01-03");
        stored.laps.push(make_lap("lap-1", "session-1"));

        assert!(save_session(&connection, stored).is_err());
        assert_eq!(connection.query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
    }
}
