use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock},
};
use chrono::Utc;
use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::query;
use query::{
    laps::get_valid_timed_laps_by_session_id,
    sessions::{get_session_by_id, save_analysis_result, update_analysis_status, has_newer_completed_session, get_training_session_headers},
    track_layouts::get_track_layout_by_id,
};

use crate::structs;
use structs::{
    AnalysisInput, AnalysisLapInput, AnalysisOutput, AnalysisStatusEvent, AnalysisTrainingInput,
    AnalysisTrainingOutput, AnalysisTrainingSessionInput, AppState, Lap, Session,
};

use crate::telemetry;
use telemetry::find_timed_lap_telemetry_path;

use crate::training;
use training::resolve_finished_training_plan_score;

const TRAINING_SESSION_LIMIT: i64 = 25;
const TRAINING_LAP_LIMIT: usize = 200;
// a global lock to ensure that only one training session is running per game/layout/car combination at a time
static TRAINING_KEYS: OnceLock<Mutex<HashMap<String, Option<Session>>>> = OnceLock::new();

#[tauri::command]
pub fn reanalyze_session(state: tauri::State<'_, AppState>, app_handle: AppHandle, session_id: String) -> Result<(), String> {
    // blocking lock to get the session and update its status to "queued"
    let session = {
        let conn = state.db_connection.lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        let mut session = get_session_by_id(&conn, &session_id)?;

        session.analysis_status = "queued".to_string();
        update_analysis_status(&conn, &session_id, "queued")?;

        session
    };

    // spawn the analysis in a separate thread
    spawn_session_analysis(app_handle, state.db_connection.clone(), session);

    Ok(())
}

pub fn spawn_session_analysis(app_handle: AppHandle, db_connection: Arc<Mutex<Connection>>, session: Session) {
    let fallback_session_id = session.id.clone();
    let training_session = session.clone();
    tauri::async_runtime::spawn(async move {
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
                        )
                    });

                if save_result.is_ok() {
                    // resolve the final score for the finished training plan associated with this session
                    // if the workout checker task finished first, this will update the final score accordingly
                    // if the analysis task finished first, then the workout checker will resolve the final score later
                    if let Err(error) = resolve_finished_training_plan_score(
                        &db_connection,
                        &training_session,
                    ) {
                        eprintln!("Training plan final score update failed: {error}");
                    }

                    emit_status(&app_handle, &session_id, "completed");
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
                eprintln!("Session analysis failed: {error}");
                set_status(&app_handle, &db_connection, &fallback_session_id, "failed");
            }
            // if the task panicked or could not be joined, also set the status to failed
            Err(error) => {
                eprintln!("Session analysis task failed: {error}");
                set_status(&app_handle, &db_connection, &fallback_session_id, "failed");
            }
        }
    });
}

fn set_status(app_handle: &AppHandle, db_connection: &Arc<Mutex<Connection>>, session_id: &str, status: &str) {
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
    let update_result = db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())
        .and_then(|conn| update_analysis_status(&conn, session_id, status));

    match update_result {
        Ok(()) => notify(session_id, status),
        Err(e) => eprintln!(
            "Failed to persist analysis status '{status}' for session {session_id}: {e}"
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
        eprintln!(
            "Failed to emit analysis status '{status}' for session {session_id}: {e}"
        );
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
    fs::create_dir_all(&directory)
        .map_err(|e| e.to_string())?;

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
fn run_analyzer(app_handle: &AppHandle, session: &Session) -> Result<(String, AnalysisOutput), String> {
    // get the track layout length
    let layout_length = {
        // get the app state, because we can't pass the db_connection into the blocking task
        let state = app_handle.state::<AppState>();
        let conn = state.db_connection.lock()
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
fn spawn_model_retraining(app_handle: AppHandle, db_connection: Arc<Mutex<Connection>>, session: Session) {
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
                    println!("Updated local analysis model for {key}")
                }
                Ok(Ok(output)) => {
                    if let Some(reason) = output.reason {
                        println!("Local model for {key} was not updated: {reason}");
                    }
                }
                Ok(Err(error)) => eprintln!("Local model training failed for {key}: {error}"),
                Err(error) => eprintln!("Local model training task failed for {key}: {error}"),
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
fn run_model_training(app_handle: &AppHandle, db_connection: &Arc<Mutex<Connection>>, session: &Session) -> Result<AnalysisTrainingOutput, String> {
    // hold the database lock only while assembling the capped historical manifest,
    // telemetry loading and Python model training happens after the lock is released
    let input = {
        let conn = db_connection.lock()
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
fn build_training_input(app_handle: &AppHandle, conn: &Connection, target: &Session) -> Result<Option<AnalysisTrainingInput>, String> {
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

fn run_analyzer_request<T: Serialize, O: serde::de::DeserializeOwned>(app_handle: &AppHandle, mode: &str, request: &T) -> Result<O, String> {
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
    serde_json::from_slice(&output?)
        .map_err(|e| format!("Invalid analyzer output: {e}"))
}

fn execute_analyzer(app_handle: &AppHandle, mode: &str, request_path: &Path) -> Result<Vec<u8>, String> {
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
        eprintln!("Session analyzer diagnostics: {diagnostics}");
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
    use crate::query::test_support::make_session;
    use std::cell::Cell;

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

        set_status_with_notifier(
            &db_connection,
            "session-1",
            "failed",
            |_, _| notification_count.set(notification_count.get() + 1),
        );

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

        assert!(enqueue_training(
            &first_key,
            make_session("first", "2026-01-01T00:00:00Z")
        )
        .is_some());
        assert!(enqueue_training(
            &second_key,
            make_session("second", "2026-01-01T00:00:00Z")
        )
        .is_some());

        assert!(finish_or_continue_training(&first_key).is_none());
        assert!(finish_or_continue_training(&second_key).is_none());
    }
}
