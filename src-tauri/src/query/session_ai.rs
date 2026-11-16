use rusqlite::{params, types::Type, Connection, OptionalExtension, Row};

use crate::structs::{
    AiErrorDetails, AiProvenance, AppState, SessionAiAnalysis, SessionAiAnalysisOutput,
    SessionAiAnalysisStatus,
};

/** Columns for the session analysis AI enhancement table */
const SESSION_AI_COLUMNS: &str = "session_id, status, generation_id, runtime_request_id, output_json, error_json, model_id, model_revision, prompt_version, requested_at, completed_at, latency_ms, load_duration_ms, generation_duration_ms, prompt_tokens, completion_tokens";

/** Retrieves the session AI analysis by the given session ID. */
pub fn get_session_ai_analysis(
    state: &AppState,
    session_id: String,
) -> Result<Option<SessionAiAnalysis>, String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    get_session_ai_analysis_by_id(&conn, &session_id)
}

pub(crate) fn get_session_ai_analysis_by_id(
    conn: &Connection,
    session_id: &str,
) -> Result<Option<SessionAiAnalysis>, String> {
    conn.query_row(
        &format!("SELECT {SESSION_AI_COLUMNS} FROM session_ai_analyses WHERE session_id = ?1"),
        [session_id],
        session_ai_analysis_from_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

/** Converts a database row into a `SessionAiAnalysis` instance. */
fn session_ai_analysis_from_row(row: &Row<'_>) -> rusqlite::Result<SessionAiAnalysis> {
    let status_text = row.get::<_, String>(1)?;
    let status = SessionAiAnalysisStatus::try_from(status_text.as_str())
        .map_err(|e| invalid_stored_ai_value(1, e))?;

    let output = row
        .get::<_, Option<String>>(4)?
        .as_deref()
        .map(|json| {
            serde_json::from_str::<SessionAiAnalysisOutput>(json)
                .map_err(|e| invalid_stored_ai_value(4, e.to_string()))
        })
        .transpose()?;

    let error = row
        .get::<_, Option<String>>(5)?
        .as_deref()
        .map(|json| {
            serde_json::from_str::<AiErrorDetails>(json)
                .map_err(|e| invalid_stored_ai_value(5, e.to_string()))
        })
        .transpose()?;

    Ok(SessionAiAnalysis {
        session_id: row.get(0)?,
        status,
        generation_id: row.get(2)?,
        runtime_request_id: row.get(3)?,
        output,
        error,
        provenance: AiProvenance {
            model_id: row.get(6)?,
            model_revision: row.get(7)?,
            prompt_version: row.get(8)?,
            requested_at: row.get(9)?,
            completed_at: row.get(10)?,
            latency_ms: optional_u64(row, 11)?,
            load_duration_ms: optional_u64(row, 12)?,
            generation_duration_ms: optional_u64(row, 13)?,
            prompt_tokens: optional_u32(row, 14)?,
            completion_tokens: optional_u32(row, 15)?,
        },
    })
}

/**
 * Saves a pending session AI analysis to the database.
 * If a record with the same session ID already exists (retry event),
 * it updates the existing record to set the status to 'pending' and resets relevant fields.
 */
pub(crate) fn save_pending_session_ai_analysis(
    conn: &Connection,
    session_id: &str,
    generation_id: &str,
    model_id: &str,
    model_revision: &str,
    prompt_version: &str,
    requested_at: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO session_ai_analyses (
            session_id, status, generation_id, model_id, model_revision,
            prompt_version, requested_at
         ) VALUES (?1, 'pending', ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(session_id) DO UPDATE SET
            status = 'pending', generation_id = excluded.generation_id,
            runtime_request_id = NULL, output_json = NULL, error_json = NULL,
            model_id = excluded.model_id, model_revision = excluded.model_revision,
            prompt_version = excluded.prompt_version, requested_at = excluded.requested_at,
            completed_at = NULL, latency_ms = NULL, load_duration_ms = NULL,
            generation_duration_ms = NULL, prompt_tokens = NULL, completion_tokens = NULL",
        params![
            session_id,
            generation_id,
            model_id,
            model_revision,
            prompt_version,
            requested_at,
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

/**
 * Sets the runtime request ID for a pending session AI analysis.
 * Returns `true` if the update was successful, `false` otherwise.
 */
pub(crate) fn set_session_ai_runtime_request(
    conn: &Connection,
    session_id: &str,
    generation_id: &str,
    runtime_request_id: &str,
    model_id: &str,
    model_revision: &str,
) -> Result<bool, String> {
    conn.execute(
        "UPDATE session_ai_analyses
         SET runtime_request_id = ?3, model_id = ?4, model_revision = ?5
         WHERE session_id = ?1 AND generation_id = ?2 AND status = 'pending'",
        params![
            session_id,
            generation_id,
            runtime_request_id,
            model_id,
            model_revision
        ],
    )
    .map(|updated| updated == 1)
    .map_err(|e| e.to_string())
}

/** Represents the completion details of a session AI analysis. */
pub(crate) struct SessionAiCompletion<'a> {
    pub output: &'a SessionAiAnalysisOutput,
    pub completed_at: &'a str,
    pub latency_ms: u64,
    pub load_duration_ms: u64,
    pub generation_duration_ms: u64,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
}

/**
 * Saves the output and completion details of a session AI analysis.
 * Returns `true` if the update was successful, `false` otherwise.
 */
pub(crate) fn complete_session_ai_analysis(
    conn: &Connection,
    session_id: &str,
    generation_id: &str,
    completion: SessionAiCompletion<'_>,
) -> Result<bool, String> {
    let output_json = serde_json::to_string(completion.output).map_err(|e| e.to_string())?;
    let latency_ms = sql_i64(completion.latency_ms);
    let load_duration_ms = sql_i64(completion.load_duration_ms);
    let generation_duration_ms = sql_i64(completion.generation_duration_ms);
    conn.execute(
        "UPDATE session_ai_analyses
         SET status = 'completed', output_json = ?3, error_json = NULL,
             completed_at = ?4, latency_ms = ?5, load_duration_ms = ?6,
             generation_duration_ms = ?7, prompt_tokens = ?8, completion_tokens = ?9
         WHERE session_id = ?1 AND generation_id = ?2 AND status = 'pending'",
        params![
            session_id,
            generation_id,
            output_json,
            completion.completed_at,
            latency_ms,
            load_duration_ms,
            generation_duration_ms,
            completion.prompt_tokens,
            completion.completion_tokens,
        ],
    )
    .map(|updated| updated == 1)
    .map_err(|e| e.to_string())
}

/**
 * Saves the error details of a failed session AI analysis.
 * Returns `true` if the update was successful, `false` otherwise.
*/
pub(crate) fn fail_session_ai_analysis(
    conn: &Connection,
    session_id: &str,
    generation_id: &str,
    status: SessionAiAnalysisStatus,
    error: &AiErrorDetails,
    completed_at: &str,
    latency_ms: Option<u64>,
) -> Result<bool, String> {
    if !matches!(
        status,
        SessionAiAnalysisStatus::Failed | SessionAiAnalysisStatus::NotAvailable
    ) {
        return Err("Session AI analysis failures must use a failure status".to_string());
    }

    let error_json = serde_json::to_string(error).map_err(|e| e.to_string())?;
    let latency_ms = latency_ms.map(sql_i64);
    conn.execute(
        "UPDATE session_ai_analyses
         SET status = ?3, error_json = ?4, completed_at = ?5, latency_ms = ?6
         WHERE session_id = ?1 AND generation_id = ?2 AND status = 'pending'",
        params![
            session_id,
            generation_id,
            status.as_str(),
            error_json,
            completed_at,
            latency_ms,
        ],
    )
    .map(|updated| updated == 1)
    .map_err(|e| e.to_string())
}

/** Removes a session AI analysis and returns the request ID of the pending generation, if present. */
pub(crate) fn clear_session_ai_analysis(
    conn: &Connection,
    session_id: &str,
) -> Result<Option<String>, String> {
    let runtime_request_id = conn
        .query_row(
            "SELECT runtime_request_id FROM session_ai_analyses
             WHERE session_id = ?1 AND status = 'pending'",
            [session_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .flatten();

    conn.execute(
        "DELETE FROM session_ai_analyses WHERE session_id = ?1",
        [session_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(runtime_request_id)
}

/** Returns a `rusqlite::Error` indicating an invalid stored AI value at the given column index. */
fn invalid_stored_ai_value(index: usize, message: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        index,
        Type::Text,
        Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            message,
        )),
    )
}

/** Returns an `Option<u64>` from the given row and column index, handling conversion from `i64`. */
fn optional_u64(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<u64>> {
    row.get::<_, Option<i64>>(index)?
        .map(|value| {
            u64::try_from(value).map_err(|e| invalid_stored_ai_value(index, e.to_string()))
        })
        .transpose()
}

/** Returns an `Option<u32>` from the given row and column index, handling conversion from `i64`. */
fn optional_u32(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<u32>> {
    row.get::<_, Option<i64>>(index)?
        .map(|value| {
            u32::try_from(value).map_err(|e| invalid_stored_ai_value(index, e.to_string()))
        })
        .transpose()
}

fn sql_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::sessions::save_session;
    use crate::query::test_support::{
        database_with_connection, make_session, state_with_connection,
    };
    use crate::structs::SessionAiCoachingAction;

    /** Creates a sample `SessionAiAnalysisOutput` instance. */
    fn output() -> SessionAiAnalysisOutput {
        SessionAiAnalysisOutput {
            session_summary: "Consistent session".into(),
            main_strengths: vec!["Stable exits".into()],
            main_weaknesses: vec!["Brake release".into()],
            prioritized_actions: vec![SessionAiCoachingAction {
                priority: 1,
                action: "Release progressively".into(),
                explanation: "This improves balance".into(),
            }],
        }
    }

    #[test]
    fn session_ai_records_round_trip_and_generation_guards_updates() {
        let mut connection = database_with_connection();
        save_session(&mut connection, make_session("session-1", "2026-01-03")).unwrap();
        save_pending_session_ai_analysis(
            &connection,
            "session-1",
            "generation-1",
            "model-1",
            "revision-1",
            "analysis.v1",
            "2026-01-04",
        )
        .unwrap();

        assert!(!set_session_ai_runtime_request(
            &connection,
            "session-1",
            "stale",
            "request-stale",
            "stale-model",
            "stale-revision",
        )
        .unwrap());
        assert!(set_session_ai_runtime_request(
            &connection,
            "session-1",
            "generation-1",
            "request-1",
            "accepted-model",
            "accepted-revision",
        )
        .unwrap());
        let stale_error = AiErrorDetails {
            code: "stale".into(),
            message: "Stale failure".into(),
            retryable: true,
        };
        assert!(!fail_session_ai_analysis(
            &connection,
            "session-1",
            "stale",
            SessionAiAnalysisStatus::Failed,
            &stale_error,
            "2026-01-05",
            Some(1),
        )
        .unwrap());
        assert!(!complete_session_ai_analysis(
            &connection,
            "session-1",
            "stale",
            SessionAiCompletion {
                output: &output(),
                completed_at: "2026-01-05",
                latency_ms: 1,
                load_duration_ms: 2,
                generation_duration_ms: 3,
                prompt_tokens: 4,
                completion_tokens: 5,
            }
        )
        .unwrap());
        assert!(complete_session_ai_analysis(
            &connection,
            "session-1",
            "generation-1",
            SessionAiCompletion {
                output: &output(),
                completed_at: "2026-01-05",
                latency_ms: 1,
                load_duration_ms: 2,
                generation_duration_ms: 3,
                prompt_tokens: 4,
                completion_tokens: 5,
            }
        )
        .unwrap());

        let state = state_with_connection(connection);
        let stored = get_session_ai_analysis(&state, "session-1".into())
            .unwrap()
            .unwrap();
        assert_eq!(stored.status, SessionAiAnalysisStatus::Completed);
        assert_eq!(stored.generation_id, "generation-1");
        assert_eq!(stored.runtime_request_id.as_deref(), Some("request-1"));
        assert_eq!(stored.output.unwrap(), output());
        assert_eq!(
            stored.provenance,
            AiProvenance {
                model_id: "accepted-model".into(),
                model_revision: "accepted-revision".into(),
                prompt_version: "analysis.v1".into(),
                requested_at: "2026-01-04".into(),
                completed_at: Some("2026-01-05".into()),
                latency_ms: Some(1),
                load_duration_ms: Some(2),
                generation_duration_ms: Some(3),
                prompt_tokens: Some(4),
                completion_tokens: Some(5),
            }
        );
    }

    #[test]
    fn session_ai_queries_reject_malformed_json_and_clear_pending_requests() {
        let mut connection = database_with_connection();
        save_session(&mut connection, make_session("session-1", "2026-01-03")).unwrap();
        save_pending_session_ai_analysis(
            &connection,
            "session-1",
            "generation-1",
            "model-1",
            "revision-1",
            "analysis.v1",
            "2026-01-04",
        )
        .unwrap();
        set_session_ai_runtime_request(
            &connection,
            "session-1",
            "generation-1",
            "request-1",
            "model-1",
            "revision-1",
        )
        .unwrap();

        assert_eq!(
            clear_session_ai_analysis(&connection, "session-1").unwrap(),
            Some("request-1".into())
        );
        assert!(get_session_ai_analysis_by_id(&connection, "session-1")
            .unwrap()
            .is_none());

        save_pending_session_ai_analysis(
            &connection,
            "session-1",
            "generation-2",
            "model-1",
            "revision-1",
            "analysis.v1",
            "2026-01-04",
        )
        .unwrap();
        connection
            .execute(
                "UPDATE session_ai_analyses SET output_json = 'invalid', status = 'completed' WHERE session_id = 'session-1'",
                [],
            )
            .unwrap();

        assert!(get_session_ai_analysis_by_id(&connection, "session-1").is_err());

        connection
            .execute(
                "UPDATE session_ai_analyses
                 SET output_json = NULL, error_json = 'invalid', status = 'failed'
                 WHERE session_id = 'session-1'",
                [],
            )
            .unwrap();
        assert!(get_session_ai_analysis_by_id(&connection, "session-1").is_err());

        connection
            .execute(
                "UPDATE session_ai_analyses
                 SET error_json = NULL, status = 'unexpected'
                 WHERE session_id = 'session-1'",
                [],
            )
            .unwrap();
        assert!(get_session_ai_analysis_by_id(&connection, "session-1").is_err());
    }
}
