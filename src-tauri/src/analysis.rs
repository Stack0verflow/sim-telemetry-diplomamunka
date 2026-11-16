use chrono::Utc;
use rusqlite::Connection;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock},
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::query;
use query::{
    laps::get_valid_timed_laps_by_session_id,
    session_ai::{
        clear_session_ai_analysis, complete_session_ai_analysis, fail_session_ai_analysis,
        get_session_ai_analysis_by_id, save_pending_session_ai_analysis,
        set_session_ai_runtime_request, SessionAiCompletion,
    },
    sessions::{
        get_session_by_id, get_training_session_headers, has_newer_completed_session,
        save_analysis_result, update_analysis_status,
    },
    track_layouts::get_track_layout_by_id,
};

use crate::structs;
use structs::{
    AiErrorDetails, AnalysisInput, AnalysisLapInput, AnalysisOutput, AnalysisStatusEvent,
    AnalysisTrainingInput, AnalysisTrainingOutput, AnalysisTrainingSessionInput, AppState, Lap,
    Session, SessionAiAnalysisOutput, SessionAiAnalysisStatus, SessionAiAnalysisStatusEvent,
    SessionAiCoachingAction,
};

use crate::local_ai::prompts::{
    build_analysis_request_v1, parse_analysis_output_v1, AnalysisPromptInputV1,
    AnalysisPromptOutputV1, AnalysisSessionSummaryV1, ANALYSIS_PROMPT_VERSION,
};
use crate::local_ai::{AiEngineError, LocalAiState};
#[cfg(test)]
use crate::local_model::default_model_identity;
use crate::local_model::selected_model;

use crate::telemetry;
use telemetry::find_timed_lap_telemetry_path;

use crate::training;
use training::resolve_finished_training_plan_score;

const TRAINING_SESSION_LIMIT: i64 = 25;
const TRAINING_LAP_LIMIT: usize = 200;
/** Event name for session AI analysis status changes. */
const SESSION_AI_ANALYSIS_STATUS_EVENT: &str = "session_ai_analysis_status_changed";
// a global lock to ensure that only one training session is running per game/layout/car combination at a time
static TRAINING_KEYS: OnceLock<Mutex<HashMap<String, Option<Session>>>> = OnceLock::new();

#[derive(Debug)]
pub(crate) struct SessionAiAnalysisJob {
    pub(crate) session_id: String,
    pub(crate) generation_id: String,
    pub(crate) prompt_input: AnalysisPromptInputV1,
}

#[tauri::command]
pub fn reanalyze_session(
    state: tauri::State<'_, AppState>,
    ai_state: tauri::State<'_, LocalAiState>,
    app_handle: AppHandle,
    session_id: String,
) -> Result<(), String> {
    // clear the previous interpretation and queue deterministic analysis atomically
    let (session, runtime_request_id) = {
        let mut conn = state
            .db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        queue_session_reanalysis(&mut conn, &session_id)?
    };

    if let Some(request_id) = runtime_request_id {
        let _ = ai_state.cancel_request(&request_id);
    }

    // spawn the analysis in a separate thread
    spawn_session_analysis(app_handle, state.db_connection.clone(), session);

    Ok(())
}

pub fn spawn_session_analysis(
    app_handle: AppHandle,
    db_connection: Arc<Mutex<Connection>>,
    session: Session,
) {
    let fallback_session_id = session.id.clone();
    let training_session = session.clone();
    tauri::async_runtime::spawn(async move {
        tracing::info!(
            session_id = %session.id,
            "Session analysis started"
        );
        set_status(&app_handle, &db_connection, &session.id, "running");

        // clone the app handle because it will be moved into the blocking task
        let analysis_app_handle = app_handle.clone();

        // run the analyzer in a blocking task to avoid blocking the async runtime
        // move || means that the variables captured by the closure will be moved into the closure, rather than borrowed
        let result = tauri::async_runtime::spawn_blocking(move || {
            run_analyzer(&analysis_app_handle, &session)
        })
        .await;

        match result {
            // if analysis completed successfully, save its result to the database and emit a status update
            // only after the result is saved, queue background model retraining for future sessions
            Ok(Ok((session_id, output))) => {
                let save_result = db_connection
                    .lock()
                    .map_err(|_| "Database lock was poisoned".to_string())
                    .and_then(|conn| {
                        save_analysis_result(
                            &conn,
                            &session_id,
                            output.reference_lap_id.as_deref(),
                            &Utc::now().to_rfc3339(),
                            &output.metrics,
                            &output.feedback,
                        )?;

                        let selected =
                            selected_model(&app_handle).map_err(|error| error.message)?;
                        let ai_job = match prepare_session_ai_analysis_job(
                            &conn,
                            &session_id,
                            selected.id,
                            selected.source_revision,
                        ) {
                            Ok(job) => Some(job),
                            Err(error) => {
                                tracing::warn!(
                                    session_id = %session_id,
                                    error = %error,
                                    "Session AI interpretation could not be prepared"
                                );
                                None
                            }
                        };

                        Ok(ai_job)
                    });

                if let Ok(ai_job) = save_result {
                    // resolve the final score for the finished training plan associated with this session
                    // if the workout checker task finished first, this will update the final score accordingly
                    // if the analysis task finished first, then the workout checker will resolve the final score later
                    if let Err(error) =
                        resolve_finished_training_plan_score(&db_connection, &training_session)
                    {
                        tracing::warn!(
                            session_id = %training_session.id,
                            error = %error,
                            "Training plan final score update failed"
                        );
                    }

                    tracing::info!(
                        session_id = %session_id,
                        "Session analysis completed"
                    );
                    emit_status(&app_handle, &session_id, "completed");

                    // if an AI analysis job was prepared, spawn it for background processing
                    if let Some(job) = ai_job {
                        spawn_session_ai_analysis(app_handle.clone(), job);
                    }

                    spawn_model_retraining(
                        app_handle.clone(),
                        db_connection.clone(),
                        training_session,
                    );
                } else {
                    set_status(&app_handle, &db_connection, &session_id, "failed");
                }
            }
            // if the analyzer returned an error, set the status to failed
            Ok(Err(error)) => {
                tracing::error!(
                    error = %error,
                    "Session analysis failed"
                );
                set_status(&app_handle, &db_connection, &fallback_session_id, "failed");
            }
            // if the task panicked or could not be joined, also set the status to failed
            Err(error) => {
                tracing::error!(
                    error = %error,
                    "Session analysis task failed"
                );
                set_status(&app_handle, &db_connection, &fallback_session_id, "failed");
            }
        }
    });
}

fn set_status(
    app_handle: &AppHandle,
    db_connection: &Arc<Mutex<Connection>>,
    session_id: &str,
    status: &str,
) {
    set_status_with_notifier(db_connection, session_id, status, |session_id, status| {
        emit_status(app_handle, session_id, status)
    });
}

/**
 * Set the analysis status for a given session and notify via the provided app handle.
 */
fn set_status_with_notifier<F>(
    db_connection: &Arc<Mutex<Connection>>,
    session_id: &str,
    status: &str,
    notify: F,
) where
    F: FnOnce(&str, &str),
{
    let update_result = db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())
        .and_then(|conn| update_analysis_status(&conn, session_id, status));

    match update_result {
        Ok(()) => notify(session_id, status),
        Err(e) => tracing::warn!(
            error = %e,
            "Failed to persist analysis status '{status}' for session {session_id}"
        ),
    }
}

fn emit_status(app_handle: &AppHandle, session_id: &str, status: &str) {
    if let Err(e) = app_handle.emit(
        "analysis_status_changed",
        AnalysisStatusEvent {
            session_id: session_id.to_string(),
            status: status.to_string(),
        },
    ) {
        tracing::warn!(
            error = %e,
            "Failed to emit analysis status '{status}' for session {session_id}"
        );
    }
}

/** Retries the AI analysis for the given session if possible. */
#[tauri::command]
pub fn retry_session_ai_analysis(
    state: tauri::State<'_, AppState>,
    app_handle: AppHandle,
    session_id: String,
) -> Result<(), String> {
    let selected = selected_model(&app_handle).map_err(|error| error.message)?;
    let job = {
        let conn = state
            .db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        prepare_retry_session_ai_analysis_job(
            &conn,
            &session_id,
            selected.id,
            selected.source_revision,
        )?
    };

    spawn_session_ai_analysis(app_handle, job);

    Ok(())
}

/** Prepares a session AI analysis job for retrying the AI analysis if it previously failed or was not available. */
fn prepare_retry_session_ai_analysis_job(
    conn: &Connection,
    session_id: &str,
    model_id: &str,
    model_revision: &str,
) -> Result<SessionAiAnalysisJob, String> {
    let analysis = get_session_ai_analysis_by_id(conn, session_id)?
        .ok_or_else(|| format!("No AI interpretation exists for session '{session_id}'"))?;
    if !matches!(
        analysis.status,
        SessionAiAnalysisStatus::Failed | SessionAiAnalysisStatus::NotAvailable
    ) {
        return Err(format!(
            "Session AI interpretation cannot be retried from status '{}'",
            analysis.status.as_str()
        ));
    }

    prepare_session_ai_analysis_job(conn, session_id, model_id, model_revision)
}

/**
 * Prepares a session AI analysis job for the given session.
 *
 * # Returns
 * A `SessionAiAnalysisJob` containing the session ID, generation ID and prompt input.
 */
fn prepare_session_ai_analysis_job(
    conn: &Connection,
    session_id: &str,
    model_id: &str,
    model_revision: &str,
) -> Result<SessionAiAnalysisJob, String> {
    let session = get_session_by_id(conn, session_id)?;
    if session.analysis_status != "completed" {
        return Err(format!(
            "Session '{session_id}' must have completed deterministic analysis before AI interpretation"
        ));
    }

    let generation_id = Uuid::new_v4().to_string();
    let requested_at = Utc::now().to_rfc3339();
    let prompt_input = build_analysis_prompt_input(&session);

    save_pending_session_ai_analysis(
        conn,
        session_id,
        &generation_id,
        model_id,
        model_revision,
        ANALYSIS_PROMPT_VERSION,
        &requested_at,
    )?;

    Ok(SessionAiAnalysisJob {
        session_id: session_id.to_string(),
        generation_id,
        prompt_input,
    })
}

/** Constructs the prompt input required for AI analysis based on the session data. */
fn build_analysis_prompt_input(session: &Session) -> AnalysisPromptInputV1 {
    let valid_lap_times: Vec<i32> = session
        .laps
        .iter()
        .filter(|lap| lap.is_valid && lap.lap_time > 0)
        .map(|lap| lap.lap_time)
        .collect();
    let best_lap_time_ms = valid_lap_times.iter().copied().min();
    let average_lap_time_ms = (!valid_lap_times.is_empty()).then(|| {
        valid_lap_times
            .iter()
            .map(|lap_time| f64::from(*lap_time))
            .sum::<f64>()
            / valid_lap_times.len() as f64
    });

    AnalysisPromptInputV1 {
        session: AnalysisSessionSummaryV1 {
            session_id: session.id.clone(),
            game_id: session.game_id.clone(),
            layout_id: session.layout_id.clone(),
            car_id: session.car_id.clone(),
            session_type: session.session_type.clone(),
            conditions: session.conditions.clone(),
            lap_count: session.laps.len(),
            valid_lap_count: valid_lap_times.len(),
            best_lap_time_ms,
            average_lap_time_ms,
            reference_lap_id: session.reference_lap_id.clone(),
        },
        metrics: session.analysis_metrics.clone(),
        feedback: session.analysis_feedback.clone(),
    }
}

/**
 * Queues a session for reanalysis by clearing any existing AI analysis and setting the status to "queued".
 *
 * # Returns
 * A tuple containing the updated session and the runtime request ID of the queued AI analysis, if one exists.
 */
fn queue_session_reanalysis(
    conn: &mut Connection,
    session_id: &str,
) -> Result<(Session, Option<String>), String> {
    let mut session = get_session_by_id(conn, session_id)?;
    let transaction = conn.transaction().map_err(|e| e.to_string())?;
    session.analysis_status = "queued".to_string();
    let runtime_request_id = clear_session_ai_analysis(&transaction, session_id)?;
    update_analysis_status(&transaction, session_id, "queued")?;
    transaction.commit().map_err(|e| e.to_string())?;

    Ok((session, runtime_request_id))
}

/** Spawns an asynchronous task to perform AI analysis using the local AI engine. */
pub(crate) fn spawn_session_ai_analysis(app_handle: AppHandle, job: SessionAiAnalysisJob) {
    emit_session_ai_analysis_status(
        &app_handle,
        &job.session_id,
        SessionAiAnalysisStatus::Pending,
    );

    let db_connection = app_handle.state::<AppState>().db_connection.clone();

    tauri::async_runtime::spawn(async move {
        let ai_state = app_handle.state::<LocalAiState>();
        let notify = |session_id: &str, status: SessionAiAnalysisStatus| {
            emit_session_ai_analysis_status(&app_handle, session_id, status);
        };

        if let Err(error) = run_session_ai_analysis_with_dependencies(
            &db_connection,
            ai_state.inner(),
            job,
            &notify,
        )
        .await
        {
            tracing::error!(
                error = %error,
                "Session AI interpretation failed to update state"
            );
        }
    });
}

/**
 * Runs the AI analysis process for a session with the provided dependencies.
 *
 * # Arguments
 * * `db_connection` - A reference to the database connection.
 * * `ai_state` - The local AI state used to submit and manage AI requests.
 * * `job` - The session AI analysis job containing the session ID, generation ID and prompt input.
 * * `notify` - A callback function to notify about the AI status changes.
 *
 * # Returns
 * `Ok(())` if the process completed successfully, or an error if it fails.
 */
pub(crate) async fn run_session_ai_analysis_with_dependencies<F>(
    db_connection: &Arc<Mutex<Connection>>,
    ai_state: &LocalAiState,
    job: SessionAiAnalysisJob,
    notify: &F,
) -> Result<(), String>
where
    F: Fn(&str, SessionAiAnalysisStatus),
{
    let request = match build_analysis_request_v1(&job.prompt_input) {
        Ok(request) => request,
        Err(error) => {
            persist_session_ai_failure(
                db_connection,
                &job,
                ai_error_details(&error),
                SessionAiAnalysisStatus::Failed,
                None,
                notify,
            )?;
            return Ok(());
        }
    };

    let started = Instant::now();
    let request_handle = ai_state.submit(request);
    let request_handle = match request_handle {
        Ok(handle) => handle,
        Err(error) => {
            let status = session_ai_status_for_error(&error);
            persist_session_ai_failure(
                db_connection,
                &job,
                ai_error_details(&error),
                status,
                Some(elapsed_millis(started)),
                notify,
            )?;
            return Ok(());
        }
    };

    let runtime_request_id = request_handle.request_id.clone();
    let request_is_current = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        set_session_ai_runtime_request(
            &conn,
            &job.session_id,
            &job.generation_id,
            &runtime_request_id,
            &request_handle.model_identity.model_id,
            &request_handle.model_identity.model_revision,
        )?
    };

    // if the request is no longer the current one, cancel it
    if !request_is_current {
        let _ = ai_state.cancel_request(&runtime_request_id);
        return Ok(());
    }

    // no database lock is held while the runtime loads or generates
    let generation_result = match request_handle.result().await {
        Ok(result) => result,
        Err(error) => {
            let status = session_ai_status_for_error(&error);
            persist_session_ai_failure(
                db_connection,
                &job,
                ai_error_details(&error),
                status,
                Some(elapsed_millis(started)),
                notify,
            )?;
            return Ok(());
        }
    };

    let output = match parse_analysis_output_v1(&generation_result.text)
        .map_err(|e| ai_error_details(&e))
        .and_then(validate_session_ai_output)
    {
        Ok(output) => output,
        Err(error) => {
            persist_session_ai_failure(
                db_connection,
                &job,
                error,
                SessionAiAnalysisStatus::Failed,
                Some(elapsed_millis(started)),
                notify,
            )?;
            return Ok(());
        }
    };

    let completed_at = Utc::now().to_rfc3339();
    let completed = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        complete_session_ai_analysis(
            &conn,
            &job.session_id,
            &job.generation_id,
            SessionAiCompletion {
                output: &output,
                completed_at: &completed_at,
                latency_ms: elapsed_millis(started),
                load_duration_ms: generation_result.load_duration_ms,
                generation_duration_ms: generation_result.generation_duration_ms,
                prompt_tokens: generation_result.prompt_tokens,
                completion_tokens: generation_result.completion_tokens,
            },
        )?
    };

    if completed {
        tracing::info!(
            session_id = %job.session_id,
            latency_ms = elapsed_millis(started),
            load_duration_ms = generation_result.load_duration_ms,
            generation_duration_ms = generation_result.generation_duration_ms,
            prompt_tokens = generation_result.prompt_tokens,
            completion_tokens = generation_result.completion_tokens,
            "Session AI interpretation completed"
        );
        notify(&job.session_id, SessionAiAnalysisStatus::Completed);
    }

    Ok(())
}

/** Persists a session AI analysis failure to the database and notifies the frontend. */
fn persist_session_ai_failure<F>(
    db_connection: &Arc<Mutex<Connection>>,
    job: &SessionAiAnalysisJob,
    error: AiErrorDetails,
    status: SessionAiAnalysisStatus,
    latency_ms: Option<u64>,
    notify: &F,
) -> Result<(), String>
where
    F: Fn(&str, SessionAiAnalysisStatus),
{
    let completed_at = Utc::now().to_rfc3339();
    let updated = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        fail_session_ai_analysis(
            &conn,
            &job.session_id,
            &job.generation_id,
            status.clone(),
            &error,
            &completed_at,
            latency_ms,
        )?
    };

    if updated {
        notify(&job.session_id, status);
    }

    Ok(())
}

/** Validates the output of a session AI analysis, ensuring it meets the required constraints. */
fn validate_session_ai_output(
    output: AnalysisPromptOutputV1,
) -> Result<SessionAiAnalysisOutput, AiErrorDetails> {
    let session_summary = validated_ai_text(output.session_summary, 2000, "session summary")?;

    if output.main_strengths.len() > 5 || output.main_weaknesses.len() > 5 {
        return Err(session_ai_validation_error(
            "Strengths and weaknesses may contain at most five items each",
        ));
    }

    let main_strengths = output
        .main_strengths
        .into_iter()
        .map(|value| validated_ai_text(value, 500, "strength"))
        .collect::<Result<Vec<_>, _>>()?;
    let main_weaknesses = output
        .main_weaknesses
        .into_iter()
        .map(|value| validated_ai_text(value, 500, "weakness"))
        .collect::<Result<Vec<_>, _>>()?;

    if !(1..=5).contains(&output.prioritized_actions.len()) {
        return Err(session_ai_validation_error(
            "Prioritized actions must contain between one and five items",
        ));
    }

    let mut priorities = HashSet::new();
    let mut prioritized_actions = output
        .prioritized_actions
        .into_iter()
        .map(|item| {
            if !priorities.insert(item.priority) {
                return Err(session_ai_validation_error(
                    "Prioritized action priorities must be unique",
                ));
            }
            Ok(SessionAiCoachingAction {
                priority: item.priority,
                action: validated_ai_text(item.action, 500, "action")?,
                explanation: validated_ai_text(item.explanation, 1000, "action explanation")?,
            })
        })
        .collect::<Result<Vec<_>, AiErrorDetails>>()?;
    prioritized_actions.sort_by_key(|item| item.priority);
    if prioritized_actions
        .iter()
        .enumerate()
        .any(|(index, item)| item.priority != index as i32 + 1)
    {
        return Err(session_ai_validation_error(
            "Prioritized action priorities must contain consecutive numbers starting from one",
        ));
    }

    Ok(SessionAiAnalysisOutput {
        session_summary,
        main_strengths,
        main_weaknesses,
        prioritized_actions,
    })
}

/** Returns the given value if it is non-empty and does not exceed the maximum character limit. */
fn validated_ai_text(
    value: String,
    maximum_characters: usize,
    field_name: &str,
) -> Result<String, AiErrorDetails> {
    let value = value.trim().to_string();
    let length = value.chars().count();
    if length == 0 || length > maximum_characters {
        return Err(session_ai_validation_error(&format!(
            "The {field_name} must be between 1 and {maximum_characters} characters long"
        )));
    }

    Ok(value)
}

/** Creates an `AiErrorDetails` object representing a session AI validation error. */
fn session_ai_validation_error(message: &str) -> AiErrorDetails {
    AiErrorDetails {
        code: "validation_failed".to_string(),
        message: message.to_string(),
        retryable: true,
    }
}

/** Emits a session AI analysis status event to the frontend. */
fn emit_session_ai_analysis_status(
    app_handle: &AppHandle,
    session_id: &str,
    status: SessionAiAnalysisStatus,
) {
    let _ = app_handle.emit(
        SESSION_AI_ANALYSIS_STATUS_EVENT,
        SessionAiAnalysisStatusEvent {
            session_id: session_id.to_string(),
            status,
        },
    );
}

/** Returns the elapsed time in milliseconds since the given `Instant`. */
fn elapsed_millis(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/** Converts an `AiEngineError` into `AiErrorDetails`. */
fn ai_error_details(error: &AiEngineError) -> AiErrorDetails {
    AiErrorDetails {
        code: error.code.clone(),
        message: error.message.clone(),
        retryable: error.retryable,
    }
}

/** Converts an `AiEngineError` into the corresponding `SessionAiAnalysisStatus`. */
fn session_ai_status_for_error(error: &AiEngineError) -> SessionAiAnalysisStatus {
    if error.code == "model_not_installed" {
        SessionAiAnalysisStatus::NotAvailable
    } else {
        SessionAiAnalysisStatus::Failed
    }
}

// return the application-data directory used for game/layout/car model artifacts,
// creating the shared analysis/models directory if it does not exist yet
fn model_directory(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let directory = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("analysis")
        .join("models");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;

    Ok(directory)
}

// resolve the packaged or development corner-map file and convert it to analyzer input
fn corner_map_path(app_handle: &AppHandle) -> Option<String> {
    resolve_analysis_file(app_handle, "corner_maps.json")
        .map(|path| path.to_string_lossy().into_owned())
}

// find the telemetry file for a lap and create the analyzer's serializable lap input
// laps without an available telemetry file are skipped
fn lap_input(app_handle: &AppHandle, lap: &Lap) -> Option<AnalysisLapInput> {
    let telemetry_path = find_timed_lap_telemetry_path(app_handle, &lap.id)
        .ok()
        .flatten()?;

    Some(AnalysisLapInput {
        id: lap.id.clone(),
        lap_number: lap.lap_number,
        lap_time: lap.lap_time,
        is_valid: lap.is_valid,
        track_conditions: lap.track_conditions.clone(),
        weather: lap.weather.clone(),
        air_temperature: lap.air_temperature,
        track_temperature: lap.track_temperature,
        grip_level: lap.grip_level.clone(),
        telemetry_path: telemetry_path.to_string_lossy().into_owned(),
    })
}

// run the analyzer in a blocking task and return the session ID and analysis output on success
fn run_analyzer(
    app_handle: &AppHandle,
    session: &Session,
) -> Result<(String, AnalysisOutput), String> {
    // get the track layout length
    let layout_length = {
        // get the app state, because we can't pass the db_connection into the blocking task
        let state = app_handle.state::<AppState>();
        let conn = state
            .db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;

        // get the track layout length from the database
        get_track_layout_by_id(&conn, &session.layout_id)?.length
    };

    // prepare the analysis input, including telemetry paths and the identifiers needed
    // to load the matching game/layout/car model without using future session data
    let input = AnalysisInput {
        session_id: session.id.clone(),
        game_id: session.game_id.clone(),
        layout_id: session.layout_id.clone(),
        car_id: session.car_id.clone(),
        layout_length,
        conditions: session.conditions.clone(),
        ended_at: session.ended_at.clone(),
        corner_map_path: corner_map_path(app_handle),
        model_directory: model_directory(app_handle)?.to_string_lossy().into_owned(),
        laps: session
            .laps
            .iter()
            .filter_map(|lap| lap_input(app_handle, lap))
            .collect(),
    };

    run_analyzer_request::<_, AnalysisOutput>(app_handle, "analyze", &input)
        .map(|output| (session.id.clone(), output))
}

// start training immediately when this model key is idle, otherwise retain only the
// newest pending session so concurrent completions cannot start overlapping trainers
fn enqueue_training(key: &str, session: Session) -> Option<Session> {
    let mut keys = TRAINING_KEYS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()?;

    // if a training session is already running for this key, queue the newest session
    // and return None
    if let Some(pending) = keys.get_mut(key) {
        if pending
            .as_ref()
            .is_none_or(|queued| session.ended_at > queued.ended_at)
        {
            *pending = Some(session);
        }

        None
    } else {
        keys.insert(key.to_string(), None);

        Some(session)
    }
}

// after one training run, return the newest queued session for the same model key,
// remove the key when no additional training request is waiting
fn finish_or_continue_training(key: &str) -> Option<Session> {
    let mut keys = TRAINING_KEYS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()?;

    let next = keys.get_mut(key)?.take();
    if next.is_none() {
        keys.remove(key);
    }

    next
}

// spawn a background task to retrain the model for the given game/layout/car combination
fn spawn_model_retraining(
    app_handle: AppHandle,
    db_connection: Arc<Mutex<Connection>>,
    session: Session,
) {
    // models are independent for each game/layout/car combination
    let key = format!(
        "{}:{}:{}",
        session.game_id, session.layout_id, session.car_id
    );

    // if a training session is already running for this key, queue the newest session
    let Some(mut session) = enqueue_training(&key, session) else {
        return;
    };

    // training is deliberately detached from analysis result persistence so the UI
    // receives the completed result without waiting for model retraining
    tauri::async_runtime::spawn(async move {
        loop {
            let training_app_handle = app_handle.clone();
            let training_connection = db_connection.clone();
            let training_session = session.clone();

            // model construction and analyzer process execution are blocking operations
            let result = tauri::async_runtime::spawn_blocking(move || {
                run_model_training(
                    &training_app_handle,
                    &training_connection,
                    &training_session,
                )
            })
            .await;

            match result {
                Ok(Ok(output)) if output.trained => {
                    tracing::info!("Updated local analysis model for {key}");
                }
                Ok(Ok(output)) => {
                    if let Some(reason) = output.reason {
                        tracing::info!(
                            reason = %reason,
                            "Local model for {key} was not updated"
                        );
                    }
                }
                Ok(Err(error)) => tracing::error!(
                    error = %error,
                    "Local model training failed for {key}"
                ),
                Err(error) => tracing::error!(
                    error = %error,
                    "Local model training task failed for {key}"
                ),
            }

            // continue with the latest session that arrived while this key was training
            let Some(next_session) = finish_or_continue_training(&key) else {
                break;
            };

            session = next_session;
        }
    });
}

// run the analyzer in training mode, returning whether a new model was trained
fn run_model_training(
    app_handle: &AppHandle,
    db_connection: &Arc<Mutex<Connection>>,
    session: &Session,
) -> Result<AnalysisTrainingOutput, String> {
    // hold the database lock only while assembling the capped historical manifest,
    // telemetry loading and Python model training happens after the lock is released
    let input = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        build_training_input(app_handle, &conn, session)?
    };

    // if the session is not the newest eligible session, skip training
    let Some(input) = input else {
        return Ok(AnalysisTrainingOutput {
            trained: false,
            reason: Some("session is not the newest eligible session".to_string()),
        });
    };

    run_analyzer_request(app_handle, "train", &input)
}

// build the training input for the analyzer, including a capped historical manifest of completed sessions
fn build_training_input(
    app_handle: &AppHandle,
    conn: &Connection,
    target: &Session,
) -> Result<Option<AnalysisTrainingInput>, String> {
    // an older reanalyzed session must never replace a model based on newer data
    if has_newer_completed_session(
        conn,
        &target.game_id,
        &target.layout_id,
        &target.car_id,
        &target.ended_at,
    )? {
        return Ok(None);
    }

    let layout_length = get_track_layout_by_id(conn, &target.layout_id)?.length;

    // query at most the newest 25 completed sessions for the matching model group
    let stored_sessions = get_training_session_headers(
        conn,
        &target.game_id,
        &target.layout_id,
        &target.car_id,
        &target.ended_at,
        TRAINING_SESSION_LIMIT,
    )?;

    let mut sessions = Vec::new();
    let mut lap_count = 0usize;
    for (session_id, ended_at, conditions) in stored_sessions {
        // cap the manifest at 200 timed laps to keep local retraining bounded
        if lap_count >= TRAINING_LAP_LIMIT {
            break;
        }

        let laps = get_valid_timed_laps_by_session_id(conn, &session_id)?;
        let inputs: Vec<_> = laps
            .iter()
            .take(TRAINING_LAP_LIMIT - lap_count)
            .filter_map(|lap| lap_input(app_handle, lap))
            .collect();
        lap_count += inputs.len();

        if !inputs.is_empty() {
            sessions.push(AnalysisTrainingSessionInput {
                session_id,
                ended_at,
                conditions,
                laps: inputs,
            });
        }
    }

    // the database query is newest-first, while the trainer expects chronological order
    sessions.reverse();

    Ok(Some(AnalysisTrainingInput {
        game_id: target.game_id.clone(),
        layout_id: target.layout_id.clone(),
        car_id: target.car_id.clone(),
        layout_length,
        corner_map_path: corner_map_path(app_handle),
        model_directory: model_directory(app_handle)?.to_string_lossy().into_owned(),
        sessions,
    }))
}

fn run_analyzer_request<T: Serialize, O: serde::de::DeserializeOwned>(
    app_handle: &AppHandle,
    mode: &str,
    request: &T,
) -> Result<O, String> {
    // create a temporary file to store either an analysis or training request
    let cache_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("analysis");

    // create the cache directory if it doesn't exist yet
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;

    // serialize the request into a uniquely named temporary JSON file
    let request_path = cache_dir.join(format!("{}.json", Uuid::new_v4()));
    fs::write(
        &request_path,
        serde_json::to_vec(request).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // execute the requested analyzer mode, then remove the temporary input file
    let output = execute_analyzer(app_handle, mode, &request_path);
    let _ = fs::remove_file(&request_path);

    // parse the successful process output into the response type expected by the caller
    serde_json::from_slice(&output?).map_err(|e| format!("Invalid analyzer output: {e}"))
}

fn execute_analyzer(
    app_handle: &AppHandle,
    mode: &str,
    request_path: &Path,
) -> Result<Vec<u8>, String> {
    // resolve the platform-specific standalone analyzer executable
    let executable = resolve_analysis_file(
        app_handle,
        if cfg!(windows) {
            "session_analyzer.exe"
        } else {
            "session_analyzer"
        },
    );

    // if the packaged executable exists, run it directly in the requested CLI mode
    let output = if let Some(executable) = executable.filter(|path| path.is_file()) {
        Command::new(executable)
            .arg("--mode")
            .arg(mode)
            .arg("--input")
            .arg(request_path)
            .output()
    }
    // otherwise, run the Python script using the system's Python interpreter
    else {
        let script = resolve_analysis_file(app_handle, "session_analyzer.py")
            .ok_or_else(|| "Session analyzer script was not found".to_string())?;
        Command::new(if cfg!(windows) { "python" } else { "python3" })
            .arg(script)
            .arg("--mode")
            .arg(mode)
            .arg("--input")
            .arg(request_path)
            .output()
    }
    .map_err(|e| format!("Failed to start session analyzer: {e}"))?;

    // return stderr as the failure reason for a non-zero exit status
    // successful diagnostics are logged without treating a version 1 fallback warning as failure
    let diagnostics = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        return Err(diagnostics);
    }
    if !diagnostics.is_empty() {
        tracing::warn!(
            diagnostics = %diagnostics,
            "Session analyzer diagnostics"
        );
    }

    Ok(output.stdout)
}

// resolves the path to an analysis file by checking packaged resources first and then the development directory
pub(crate) fn resolve_analysis_file(app_handle: &AppHandle, file_name: &str) -> Option<PathBuf> {
    // try to find the file in the resource directory first
    let resource = app_handle
        .path()
        .resource_dir()
        .ok()?
        .join("analysis")
        .join(file_name);

    if resource.is_file() {
        return Some(resource);
    }

    // if the resource file does not exist, check src-tauri/analysis during development
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("analysis")
        .join(file_name);

    development.is_file().then_some(development)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::{make_lap, make_session};
    use std::cell::Cell;

    /** Returns a valid `AnalysisPromptOutputV1` instance. */
    fn valid_session_ai_prompt_output() -> AnalysisPromptOutputV1 {
        AnalysisPromptOutputV1 {
            session_summary: "Summary".into(),
            main_strengths: vec!["Stable exits".into()],
            main_weaknesses: vec!["Brake release".into()],
            prioritized_actions: vec![valid_session_ai_action(1)],
        }
    }

    /** Returns a valid `AnalysisCoachingActionV1` instance with the given priority. */
    fn valid_session_ai_action(
        priority: i32,
    ) -> crate::local_ai::prompts::AnalysisCoachingActionV1 {
        crate::local_ai::prompts::AnalysisCoachingActionV1 {
            priority,
            action: "Action".into(),
            explanation: "Explanation".into(),
        }
    }

    /** Asserts that mutating a valid `AnalysisPromptOutputV1` instance results in a validation failure. */
    fn assert_session_ai_validation_failure(mutate: impl FnOnce(&mut AnalysisPromptOutputV1)) {
        let mut output = valid_session_ai_prompt_output();
        mutate(&mut output);
        assert_eq!(
            validate_session_ai_output(output).unwrap_err().code,
            "validation_failed"
        );
    }

    #[test]
    fn analysis_prompt_snapshot_uses_only_valid_timed_laps() {
        let mut session = make_session("session-1", "2026-01-03");
        session.reference_lap_id = Some("valid".into());
        session
            .analysis_metrics
            .push(crate::structs::AnalysisMetrics {
                metrics_type: "pace consistency".into(),
                value: 82,
                raw_value: Some(0.2),
                unit: Some("score".into()),
                confidence: 0.9,
                sample_count: 2,
            });
        session
            .analysis_feedback
            .push(crate::structs::AnalysisFeedback {
                feedback_type: "weakness".into(),
                message: "Brake release".into(),
                corner: Some(3),
                severity: Some("medium".into()),
                confidence: 0.8,
                estimated_time_loss: Some(120),
                evidence: Some("Two laps".into()),
                supporting_lap_ids: vec!["valid".into()],
                track_position_start: Some(0.2),
                track_position_end: Some(0.3),
            });

        let mut valid = make_lap("valid", "session-1");
        valid.lap_time = 90000;
        let mut second_valid = make_lap("second", "session-1");
        second_valid.lap_time = 92000;
        let mut invalid = make_lap("invalid", "session-1");
        invalid.lap_time = 80000;
        invalid.is_valid = false;
        let mut untimed = make_lap("untimed", "session-1");
        untimed.lap_time = 0;
        session.laps = vec![valid, second_valid, invalid, untimed];

        let input = build_analysis_prompt_input(&session);
        assert_eq!(input.session.lap_count, 4);
        assert_eq!(input.session.valid_lap_count, 2);
        assert_eq!(input.session.best_lap_time_ms, Some(90000));
        assert_eq!(input.session.average_lap_time_ms, Some(91000.0));
        assert_eq!(input.session.reference_lap_id.as_deref(), Some("valid"));
        assert_eq!(input.metrics[0].confidence, 0.9);
        assert_eq!(input.feedback[0].supporting_lap_ids, ["valid"]);
        assert_eq!(input.feedback[0].track_position_end, Some(0.3));

        session.laps.iter_mut().for_each(|lap| lap.is_valid = false);
        let input = build_analysis_prompt_input(&session);
        assert_eq!(input.session.valid_lap_count, 0);
        assert!(input.session.best_lap_time_ms.is_none());
        assert!(input.session.average_lap_time_ms.is_none());
    }

    #[test]
    fn session_ai_validation_trims_sorts_and_enforces_all_limits() {
        let output = validate_session_ai_output(AnalysisPromptOutputV1 {
            session_summary: "  Summary  ".into(),
            main_strengths: vec!["  Stable exits ".into()],
            main_weaknesses: vec![],
            prioritized_actions: vec![
                crate::local_ai::prompts::AnalysisCoachingActionV1 {
                    priority: 2,
                    action: " Second ".into(),
                    explanation: " Later ".into(),
                },
                crate::local_ai::prompts::AnalysisCoachingActionV1 {
                    priority: 1,
                    action: " First ".into(),
                    explanation: " Now ".into(),
                },
            ],
        })
        .unwrap();
        assert_eq!(output.session_summary, "Summary");
        assert_eq!(output.main_strengths, ["Stable exits"]);
        assert_eq!(output.prioritized_actions[0].priority, 1);
        assert_eq!(output.prioritized_actions[0].action, "First");

        let boundary_output = validate_session_ai_output(AnalysisPromptOutputV1 {
            session_summary: "s".repeat(2000),
            main_strengths: vec!["s".repeat(500); 5],
            main_weaknesses: vec!["w".repeat(500); 5],
            prioritized_actions: (1..=5)
                .map(
                    |priority| crate::local_ai::prompts::AnalysisCoachingActionV1 {
                        priority,
                        action: "a".repeat(500),
                        explanation: "e".repeat(1000),
                    },
                )
                .collect(),
        })
        .unwrap();
        assert_eq!(boundary_output.session_summary.chars().count(), 2000);
        assert_eq!(boundary_output.main_strengths.len(), 5);
        assert_eq!(boundary_output.main_weaknesses.len(), 5);
        assert_eq!(boundary_output.prioritized_actions.len(), 5);

        assert_session_ai_validation_failure(|output| output.session_summary = " ".into());
        assert_session_ai_validation_failure(|output| output.session_summary = "s".repeat(2001));
        assert_session_ai_validation_failure(|output| {
            output.main_strengths = vec!["strength".into(); 6]
        });
        assert_session_ai_validation_failure(|output| {
            output.main_weaknesses = vec!["weakness".into(); 6]
        });
        assert_session_ai_validation_failure(|output| output.main_strengths = vec![" ".into()]);
        assert_session_ai_validation_failure(|output| {
            output.main_strengths = vec!["s".repeat(501)]
        });
        assert_session_ai_validation_failure(|output| output.main_weaknesses = vec![" ".into()]);
        assert_session_ai_validation_failure(|output| {
            output.main_weaknesses = vec!["w".repeat(501)]
        });
        assert_session_ai_validation_failure(|output| output.prioritized_actions.clear());
        assert_session_ai_validation_failure(|output| {
            output.prioritized_actions = (1..=6).map(valid_session_ai_action).collect()
        });
        assert_session_ai_validation_failure(|output| {
            output.prioritized_actions[0].action = " ".into()
        });
        assert_session_ai_validation_failure(|output| {
            output.prioritized_actions[0].action = "a".repeat(501)
        });
        assert_session_ai_validation_failure(|output| {
            output.prioritized_actions[0].explanation = " ".into()
        });
        assert_session_ai_validation_failure(|output| {
            output.prioritized_actions[0].explanation = "e".repeat(1001)
        });
        assert_session_ai_validation_failure(|output| {
            output.prioritized_actions =
                vec![valid_session_ai_action(1), valid_session_ai_action(1)]
        });
        assert_session_ai_validation_failure(|output| {
            output.prioritized_actions =
                vec![valid_session_ai_action(1), valid_session_ai_action(3)]
        });
        assert_session_ai_validation_failure(|output| output.prioritized_actions[0].priority = 0);
        assert_session_ai_validation_failure(|output| output.prioritized_actions[0].priority = -1);
    }

    #[test]
    fn reanalysis_clears_interpretation_and_returns_pending_request() {
        let mut conn = crate::query::test_support::database_with_connection();
        crate::query::sessions::save_session(&mut conn, make_session("session-1", "2026-01-03"))
            .unwrap();
        save_pending_session_ai_analysis(
            &conn,
            "session-1",
            "generation-1",
            "model-1",
            "revision-1",
            ANALYSIS_PROMPT_VERSION,
            "2026-01-04",
        )
        .unwrap();
        set_session_ai_runtime_request(
            &conn,
            "session-1",
            "generation-1",
            "request-1",
            "model-1",
            "revision-1",
        )
        .unwrap();

        let (session, request_id) = queue_session_reanalysis(&mut conn, "session-1").unwrap();
        assert_eq!(session.analysis_status, "queued");
        assert_eq!(request_id.as_deref(), Some("request-1"));
        assert_eq!(
            get_session_by_id(&conn, "session-1")
                .unwrap()
                .analysis_status,
            "queued"
        );
        assert!(get_session_ai_analysis_by_id(&conn, "session-1")
            .unwrap()
            .is_none());
    }

    #[test]
    fn retry_replaces_only_failed_or_unavailable_interpretations() {
        let mut conn = crate::query::test_support::database_with_connection();
        let default_model = default_model_identity();
        crate::query::sessions::save_session(&mut conn, make_session("session-1", "2026-01-03"))
            .unwrap();
        save_pending_session_ai_analysis(
            &conn,
            "session-1",
            "generation-1",
            "model-1",
            "revision-1",
            ANALYSIS_PROMPT_VERSION,
            "2026-01-04",
        )
        .unwrap();
        assert!(prepare_retry_session_ai_analysis_job(
            &conn,
            "session-1",
            &default_model.model_id,
            &default_model.model_revision,
        )
        .is_err());

        conn.execute(
            "UPDATE session_ai_analyses SET status = 'failed' WHERE session_id = 'session-1'",
            [],
        )
        .unwrap();
        let job = prepare_retry_session_ai_analysis_job(
            &conn,
            "session-1",
            &default_model.model_id,
            &default_model.model_revision,
        )
        .unwrap();
        assert_eq!(job.session_id, "session-1");
        assert_ne!(job.generation_id, "generation-1");
        assert_eq!(
            get_session_ai_analysis_by_id(&conn, "session-1")
                .unwrap()
                .unwrap()
                .status,
            SessionAiAnalysisStatus::Pending
        );

        crate::query::sessions::save_session(&mut conn, make_session("session-2", "2026-01-04"))
            .unwrap();
        save_pending_session_ai_analysis(
            &conn,
            "session-2",
            "generation-2",
            "model-1",
            "revision-1",
            ANALYSIS_PROMPT_VERSION,
            "2026-01-05",
        )
        .unwrap();
        conn.execute(
            "UPDATE session_ai_analyses SET status = 'not_available' WHERE session_id = 'session-2'",
            [],
        )
        .unwrap();
        let unavailable_job = prepare_retry_session_ai_analysis_job(
            &conn,
            "session-2",
            &default_model.model_id,
            &default_model.model_revision,
        )
        .unwrap();
        assert_eq!(unavailable_job.session_id, "session-2");
        assert_ne!(unavailable_job.generation_id, "generation-2");
        assert_eq!(
            get_session_ai_analysis_by_id(&conn, "session-2")
                .unwrap()
                .unwrap()
                .status,
            SessionAiAnalysisStatus::Pending
        );

        let mut incomplete_session = make_session("session-3", "2026-01-05");
        incomplete_session.analysis_status = "failed".into();
        crate::query::sessions::save_session(&mut conn, incomplete_session).unwrap();
        save_pending_session_ai_analysis(
            &conn,
            "session-3",
            "generation-3",
            "model-1",
            "revision-1",
            ANALYSIS_PROMPT_VERSION,
            "2026-01-06",
        )
        .unwrap();
        conn.execute(
            "UPDATE session_ai_analyses SET status = 'failed' WHERE session_id = 'session-3'",
            [],
        )
        .unwrap();
        assert!(prepare_retry_session_ai_analysis_job(
            &conn,
            "session-3",
            &default_model.model_id,
            &default_model.model_revision,
        )
        .unwrap_err()
        .contains("must have completed deterministic analysis"));
        assert!(prepare_retry_session_ai_analysis_job(
            &conn,
            "missing",
            &default_model.model_id,
            &default_model.model_revision,
        )
        .is_err());
    }

    #[test]
    fn status_notifications_follow_successful_persistence() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                analysis_status TEXT NOT NULL,
                is_synced INTEGER NOT NULL
            );
            INSERT INTO sessions (id, analysis_status, is_synced)
            VALUES ('session-1', 'queued', 1);",
        )
        .unwrap();

        let db_connection = Arc::new(Mutex::new(conn));
        let notification_count = Cell::new(0);

        set_status_with_notifier(
            &db_connection,
            "session-1",
            "failed",
            |session_id, status| {
                let conn = db_connection.lock().unwrap();
                let persisted: (String, bool) = conn
                    .query_row(
                        "SELECT analysis_status, is_synced FROM sessions WHERE id = ?1",
                        [session_id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .unwrap();

                assert_eq!(status, "failed");
                assert_eq!(persisted, ("failed".to_string(), false));
                notification_count.set(notification_count.get() + 1);
            },
        );

        assert_eq!(notification_count.get(), 1);
    }

    #[test]
    fn failed_status_persistence_does_not_notify() {
        let db_connection = Arc::new(Mutex::new(Connection::open_in_memory().unwrap()));
        let notification_count = Cell::new(0);

        set_status_with_notifier(&db_connection, "session-1", "failed", |_, _| {
            notification_count.set(notification_count.get() + 1)
        });

        assert_eq!(notification_count.get(), 0);
    }

    #[test]
    fn training_queue_runs_one_session_and_retains_only_the_newest_pending_one() {
        let key = format!("test:{}", Uuid::new_v4());

        let first = make_session("first", "2026-01-01T00:00:00Z");
        let middle = make_session("middle", "2026-01-02T00:00:00Z");
        let older = make_session("older", "2025-12-31T00:00:00Z");
        let newest = make_session("newest", "2026-01-03T00:00:00Z");

        assert_eq!(enqueue_training(&key, first).unwrap().id, "first");
        assert!(enqueue_training(&key, middle).is_none());
        assert!(enqueue_training(&key, older).is_none());

        assert_eq!(finish_or_continue_training(&key).unwrap().id, "middle");

        assert!(enqueue_training(&key, newest).is_none());
        assert_eq!(finish_or_continue_training(&key).unwrap().id, "newest");
        assert!(finish_or_continue_training(&key).is_none());
        assert!(finish_or_continue_training(&key).is_none());

        let restarted = make_session("restarted", "2026-01-04T00:00:00Z");
        assert_eq!(enqueue_training(&key, restarted).unwrap().id, "restarted");
        assert!(finish_or_continue_training(&key).is_none());
    }

    #[test]
    fn training_queues_are_independent_per_model_key() {
        let first_key = format!("test:first:{}", Uuid::new_v4());
        let second_key = format!("test:second:{}", Uuid::new_v4());

        assert!(
            enqueue_training(&first_key, make_session("first", "2026-01-01T00:00:00Z")).is_some()
        );
        assert!(
            enqueue_training(&second_key, make_session("second", "2026-01-01T00:00:00Z")).is_some()
        );

        assert!(finish_or_continue_training(&first_key).is_none());
        assert!(finish_or_continue_training(&second_key).is_none());
    }
}
