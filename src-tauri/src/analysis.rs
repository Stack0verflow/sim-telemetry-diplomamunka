use std::{fs, path::{Path, PathBuf}, process::Command, sync::{Arc, Mutex}};
use chrono::Utc;
use rusqlite::Connection;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::query;
use query::{
    sessions::{get_session_by_id, save_analysis_result, update_analysis_status},
    track_layouts::get_track_layout_by_id,
};

use crate::structs;
use structs::{AnalysisLapInput, AnalysisInput, AnalysisOutput, AnalysisStatusEvent, AppState, Session};

use crate::telemetry;
use telemetry::find_timed_lap_telemetry_path;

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
            // if the task completed successfully, save the analysis result to the database and emit a status update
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
                    emit_status(&app_handle, &session_id, "completed");
                } else {
                    set_status(&app_handle, &db_connection, &session_id, "failed");
                }
            }
            // if the task completed with an error, set the status to failed
            Ok(Err(error)) => {
                eprintln!("Session analysis failed: {error}");
                set_status(&app_handle, &db_connection, &fallback_session_id, "failed");
            }
            // if the task panicked, also set the status to failed
            Err(error) => {
                eprintln!("Session analysis task failed: {error}");
                set_status(&app_handle, &db_connection, &fallback_session_id, "failed");
            }
        }
    });
}

fn set_status(app_handle: &AppHandle, db_connection: &Arc<Mutex<Connection>>, session_id: &str, status: &str) {
    if let Ok(conn) = db_connection.lock() {
        let _ = update_analysis_status(&conn, session_id, status);
    }
    emit_status(app_handle, session_id, status);
}

fn emit_status(app_handle: &AppHandle, session_id: &str, status: &str) {
    let _ = app_handle.emit(
        "analysis_status_changed",
        AnalysisStatusEvent {
            session_id: session_id.to_string(),
            status: status.to_string(),
        },
    );
}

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

    // find the telemetry files for each lap and create the AnalysisLapInput objects
    let laps = session.laps
        .iter()
        .filter_map(|lap| {
            let telemetry_path = find_timed_lap_telemetry_path(app_handle, &lap.id)
                .ok()
                .flatten()?;
            Some(AnalysisLapInput {
                id: lap.id.clone(),
                lap_number: lap.lap_number,
                lap_time: lap.lap_time,
                is_valid: lap.is_valid,
                track_conditions: lap.track_conditions.clone(),
                telemetry_path: telemetry_path.to_string_lossy().into_owned(),
            })
        })
        .collect();

    // prepare the input for the analyzer
    let input = AnalysisInput {
        session_id: session.id.clone(),
        layout_id: session.layout_id.clone(),
        layout_length,
        conditions: session.conditions.clone(),
        corner_map_path: resolve_analysis_file(app_handle, "corner_maps.json")
            .map(|path| path.to_string_lossy().into_owned()),
        laps,
    };

    // create a temporary file to store the input for the analyzer
    let cache_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("analysis");

    // create the cache directory if it doesn't exist yet
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;

    // write the input to a temporary file
    let request_path = cache_dir.join(format!("{}.json", Uuid::new_v4()));
    fs::write(
        &request_path,
        serde_json::to_vec(&input).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // execute the analyzer on the temporary file
    let output = execute_analyzer(app_handle, &request_path);

    // remove the temporary file after the analysis is complete
    let _ = fs::remove_file(&request_path);

    output.map(|result| (session.id.clone(), result))
}

fn execute_analyzer(app_handle: &AppHandle, request_path: &Path) -> Result<AnalysisOutput, String> {
    // resolve the path to the analyzer executable based on the OS
    let executable = resolve_analysis_file(
        app_handle,
        if cfg!(windows) {
            "session_analyzer.exe"
        } else {
            "session_analyzer"
        },
    );

    // if the executable exists, run it directly
    let output = if let Some(executable) = executable.filter(|path| path.is_file()) {
        Command::new(executable)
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
            .arg("--input")
            .arg(request_path)
            .output()
    }
    .map_err(|e| format!("Failed to start session analyzer: {e}"))?;

    // return an error if the analyzer exited with a non-zero status code,
    // otherwise parse the standard output as JSON and return it
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }

    serde_json::from_slice(&output.stdout).map_err(|e| format!("Invalid analyzer output: {e}"))
}

// resolves the path to an analysis file, checking both the resource directory and the development directory
pub(crate) fn resolve_analysis_file(app_handle: &AppHandle, file_name: &str) -> Option<PathBuf> {
    // tries to find the file in the resource directory first
    let resource = app_handle
        .path()
        .resource_dir()
        .ok()?
        .join("analysis")
        .join(file_name);

    if resource.is_file() {
        return Some(resource);
    }

    // if the resource file doesn't exist, check the development directory
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("analysis")
        .join(file_name);
    development.is_file().then_some(development)
}
