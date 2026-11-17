pub(crate) mod model;
mod recorder;
mod runtime;
mod source;
mod sources;
mod storage;

use chrono::{DateTime, Utc};
use std::fmt::Display;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::{
    analysis::spawn_session_analysis,
    query::{
        games::get_game_by_state, sessions::save_session, track_layouts::get_track_layout_by_state,
    },
    structs::{AppState, Game, Session, SessionFinalizedEvent, TrackLayout},
    telemetry::model::{ListenerTaskOutput, SamplingRate},
    training::spawn_workout_progress_check,
};

pub use storage::load_lap_telemetry;
pub(crate) use storage::{find_timed_lap_telemetry_path, get_session_telemetry_time_range};

#[tauri::command]
pub async fn start_session(state: State<'_, AppState>, app_handle: AppHandle, sampling_rate: SamplingRate) -> Result<(), String> {
    // finalize any previously finished telemetry session before starting a new one
    if let Some(finished) = state.telemetry.take_finished().await? {
        finalize_listener_output(&state, &app_handle, finished)?;
    }

    // create a new telemetry session object
    let session = Session {
        id: Uuid::new_v4().to_string(),
        user_id: None,
        game_id: String::new(),
        layout_id: String::new(),
        car_id: String::new(),
        status: "started".to_string(),
        length: 0,
        session_type: String::new(),
        is_online: false,
        started_at: Utc::now().to_rfc3339(),
        ended_at: String::new(),
        conditions: String::new(),
        average_temperature: 0.0,
        analysis_status: "not_started".to_string(),
        analysis_generated_at: None,
        reference_lap_id: None,
        analysis_metrics: vec![],
        analysis_feedback: vec![],
        is_synced: false,
        sync_excluded: false,
        sync_owner_id: None,
        server_is_public: None,
        last_synced_metadata_hash: None,
        needs_setup_link_refresh: false,
        laps: vec![],
    };

    // start the telemetry listener with the new session
    state.telemetry.start(app_handle, sampling_rate, session)?;
    tracing::info!("Telemetry session started. Waiting for a supported running game");

    Ok(())
}

#[tauri::command]
pub async fn stop_session(state: State<'_, AppState>, app_handle: AppHandle) -> Result<(), String> {
    // stop the current telemetry session and finalize its output if available
    if let Some(output) = state.telemetry.stop().await? {
        finalize_listener_output(&state, &app_handle, output)?;
        tracing::info!("Telemetry recording stopped");
    }

    Ok(())
}

// finalizes the listener output by processing the recorded session and saving it to the database
fn finalize_listener_output(state: &State<'_, AppState>, app_handle: &AppHandle, output: ListenerTaskOutput) -> Result<(), String> {
    // if there is no recording, return
    let Some(recording) = output.recorder else {
        return Ok(());
    };

    let mut session = recording.session;
    // if there are no completed laps, return
    if session.laps.is_empty() {
        return Ok(());
    }

    // prepare session for finalization
    let identity = recording.identity
        .ok_or_else(|| "Recorded telemetry is missing its game identity".to_string())?;
    session.ended_at = Utc::now().to_rfc3339();
    session.status = "finished".to_string();
    session.session_type = identity.session_type;
    session.is_online = identity.is_online;

    let start = DateTime::parse_from_rfc3339(&session.started_at)
        .map_err(|e| format!("Invalid session start timestamp: {e}"))?
        .with_timezone(&Utc);
    let end = DateTime::parse_from_rfc3339(&session.ended_at)
        .map_err(|e| format!("Invalid session end timestamp: {e}"))?
        .with_timezone(&Utc);
    session.length = (end - start).num_milliseconds();

    let first_conditions = session.laps[0].track_conditions.clone();
    session.conditions = if session.laps
        .iter()
        .all(|lap| lap.track_conditions == first_conditions)
    {
        first_conditions
    } else {
        "changable".to_string()
    };

    session.average_temperature = session.laps
        .iter()
        .map(|lap| lap.air_temperature)
        .sum::<f32>()
        / session.laps.len() as f32;
    session.analysis_status = "queued".to_string();

    // save session to the database
    {
        let mut db_connection = state.db_connection
            .lock()
            .map_err(|e| e.to_string())?;

        let game: Game = get_game_by_state(&db_connection, &identity.game_abbreviation)?;
        let layout: TrackLayout = get_track_layout_by_state(
            &db_connection,
            &identity.track_abbreviation,
            Some(identity.layout_name),
        )?;

        session.game_id = game.id;
        session.layout_id = layout.id;
        session.car_id = identity.car_id;

        save_session(&mut db_connection, session.clone())?;
    }

    tracing::info!("Session ended with {} completed lap(s)", session.laps.len());

    // after the session has been saved to the database, run post-commit tasks
    let session_id = session.id.clone();
    run_post_commit_tasks(
        &session_id,
        |session_id| {
            app_handle.emit(
                "session_finalized",
                SessionFinalizedEvent {
                    session_id: session_id.to_string(),
                },
            )
        },
        || {
            // spawn analysis and progress check tasks after the finalized event
            spawn_session_analysis(
                app_handle.clone(),
                state.db_connection.clone(),
                session.clone(),
            );
            spawn_workout_progress_check(
                app_handle.clone(),
                state.db_connection.clone(),
                session,
            );
        },
    );

    Ok(())
}

/**
 * Runs notification and background work after session persistence has successfully completed.
 * Notification delivery is best effort and never prevents analysis or workout processing for
 * an already committed session.
 */
fn run_post_commit_tasks<E, N, B>(session_id: &str, notify: N, background_work: B)
where
    E: Display,
    N: FnOnce(&str) -> Result<(), E>,
    B: FnOnce(),
{
    if let Err(error) = notify(session_id) {
        tracing::warn!(
            error = %error,
            "Failed to emit finalized session event"
        );
    }

    background_work();
}

#[cfg(test)]
mod tests {
    use super::run_post_commit_tasks;
    use std::cell::{Cell, RefCell};

    #[test]
    fn post_commit_tasks_notify_once_before_starting_background_work() {
        let order = RefCell::new(Vec::new());

        run_post_commit_tasks(
            "session-1",
            |session_id| {
                order.borrow_mut().push(format!("event:{session_id}"));
                Ok::<_, String>(())
            },
            || order.borrow_mut().push("background".to_string()),
        );

        assert_eq!(
            order.into_inner(),
            vec!["event:session-1".to_string(), "background".to_string()]
        );
    }

    #[test]
    fn event_delivery_failure_does_not_prevent_background_work() {
        let background_started = Cell::new(false);

        run_post_commit_tasks(
            "session-1",
            |_| Err("event delivery failed"),
            || background_started.set(true),
        );

        assert!(background_started.get());
    }
}
