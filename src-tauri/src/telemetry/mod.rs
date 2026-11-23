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
    query::{
        games::get_game_by_state, sessions::save_session, track_layouts::get_track_layout_by_state,
    },
    structs::{AppState, Game, Session, SessionFinalizedEvent, TrackLayout},
    telemetry::model::{ListenerTaskOutput, SamplingRate},
};

#[cfg(not(feature = "e2e"))]
use crate::analysis::spawn_session_analysis;
use crate::training::spawn_workout_progress_check;

#[cfg(feature = "e2e")]
pub(crate) use sources::e2e::{fail_next_connection, reset_connection_behavior};
pub use storage::load_lap_telemetry;
#[cfg(feature = "e2e")]
pub(crate) use storage::{
    append_telemetry_to_file, compress_file, get_lap_telemetry_path_in_directory,
    get_telemetry_directory,
};
pub(crate) use storage::{find_timed_lap_telemetry_path, get_session_telemetry_time_range};

#[tauri::command]
pub async fn start_session(
    state: State<'_, AppState>,
    app_handle: AppHandle,
    sampling_rate: SamplingRate,
) -> Result<(), String> {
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

/** Finalizes the listener output by processing the recorded session and saving it to the database. */
fn finalize_listener_output(
    state: &State<'_, AppState>,
    app_handle: &AppHandle,
    output: ListenerTaskOutput,
) -> Result<(), String> {
    finalize_listener_output_with_dependencies(
        state.inner(),
        output,
        Utc::now(),
        |session_id| {
            app_handle.emit(
                "session_finalized",
                SessionFinalizedEvent {
                    session_id: session_id.to_string(),
                },
            )
        },
        |session| {
            #[cfg(not(feature = "e2e"))]
            spawn_session_analysis(
                app_handle.clone(),
                state.db_connection.clone(),
                session.clone(),
            );

            spawn_workout_progress_check(app_handle.clone(), state.db_connection.clone(), session);
        },
    )?;
    Ok(())
}

/** Finalizes and persists a recording while keeping notification/background boundaries injectable. */
fn finalize_listener_output_with_dependencies<E, N, B>(
    state: &AppState,
    output: ListenerTaskOutput,
    ended_at: DateTime<Utc>,
    notify: N,
    background_work: B,
) -> Result<Option<Session>, String>
where
    E: Display,
    N: FnOnce(&str) -> Result<(), E>,
    B: FnOnce(Session),
{
    // if there is no recording, return
    let Some(recording) = output.recorder else {
        return Ok(None);
    };

    let mut session = recording.session;
    // if there are no completed laps, return
    if session.laps.is_empty() {
        return Ok(None);
    }

    // prepare session for finalization
    let identity = recording
        .identity
        .ok_or_else(|| "Recorded telemetry is missing its game identity".to_string())?;
    session.ended_at = ended_at.to_rfc3339();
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
    session.conditions = if session
        .laps
        .iter()
        .all(|lap| lap.track_conditions == first_conditions)
    {
        first_conditions
    } else {
        "changable".to_string()
    };

    session.average_temperature = session
        .laps
        .iter()
        .map(|lap| lap.air_temperature)
        .sum::<f32>()
        / session.laps.len() as f32;
    session.analysis_status = "queued".to_string();

    // save session to the database
    {
        let mut db_connection = state.db_connection.lock().map_err(|e| e.to_string())?;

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
    let completed_session = session.clone();
    run_post_commit_tasks(&session_id, notify, || background_work(session));

    Ok(Some(completed_session))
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
    use super::{finalize_listener_output_with_dependencies, run_post_commit_tasks};
    use crate::{
        query::{
            sessions::get_session_by_id,
            test_support::{
                database_with_connection, make_lap, make_session, state_with_connection,
            },
        },
        telemetry::model::{ListenerTaskOutput, RecorderOutcome, SessionIdentity},
    };
    use chrono::{TimeZone, Utc};
    use std::{
        cell::{Cell, RefCell},
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
    };

    /** Returns a new session finalization state for testing. */
    fn finalization_state() -> crate::structs::AppState {
        let connection = database_with_connection();
        connection
            .execute_batch(
                "CREATE TABLE tracks (
                    id TEXT PRIMARY KEY, name TEXT, abbreviation TEXT, is_clockwise INTEGER
                 );
                 INSERT INTO tracks VALUES ('track-1', 'Test Track', 'TRACK', 1);
                 CREATE TABLE track_layouts (
                    id TEXT PRIMARY KEY, track_id TEXT, name TEXT, length INTEGER, turns INTEGER
                 );
                 INSERT INTO track_layouts VALUES ('layout-1', 'track-1', 'Layout', 5000, 10);",
            )
            .unwrap();
        state_with_connection(connection)
    }

    /** Returns a listener task output with the specified number of recorded laps for testing. */
    fn recording(laps: usize) -> ListenerTaskOutput {
        let mut session = make_session("session-final", "");
        session.started_at = "2026-01-01T12:00:00Z".into();
        session.status = "started".into();
        session.analysis_status = "not_started".into();
        session.game_id.clear();
        session.layout_id.clear();
        session.car_id.clear();
        session.laps = (0..laps)
            .map(|index| {
                let mut lap = make_lap(&format!("lap-{index}"), "session-final");
                lap.lap_number = index as i32 + 1;
                lap.air_temperature = 20.0 + index as f32 * 4.0;
                if index > 0 {
                    lap.track_conditions = "wet".into();
                }
                lap
            })
            .collect();
        ListenerTaskOutput {
            recorder: Some(RecorderOutcome {
                session,
                identity: Some(SessionIdentity {
                    game_abbreviation: "ACC".into(),
                    track_abbreviation: "TRACK".into(),
                    layout_name: "Layout".into(),
                    car_id: "car-1".into(),
                    session_type: "practice".into(),
                    is_online: true,
                }),
            }),
            error: None,
        }
    }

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

    #[test]
    fn finalization_persists_complete_session_before_notification_and_background_work() {
        let state = finalization_state();
        let order = RefCell::new(Vec::new());
        let completed = finalize_listener_output_with_dependencies(
            &state,
            recording(2),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 5, 0).unwrap(),
            |session_id| {
                let stored =
                    get_session_by_id(&state.db_connection.lock().unwrap(), session_id).unwrap();
                order.borrow_mut().push(format!("event:{}", stored.status));
                Ok::<_, String>(())
            },
            |session| {
                order
                    .borrow_mut()
                    .push(format!("background:{}", session.laps.len()))
            },
        )
        .unwrap()
        .unwrap();

        assert_eq!(completed.length, 300_000);
        assert_eq!(completed.status, "finished");
        assert_eq!(completed.session_type, "practice");
        assert!(completed.is_online);
        assert_eq!(completed.game_id, "game-1");
        assert_eq!(completed.layout_id, "layout-1");
        assert_eq!(completed.car_id, "car-1");
        assert_eq!(completed.conditions, "changable");
        assert_eq!(completed.average_temperature, 22.0);
        assert_eq!(completed.analysis_status, "queued");
        assert_eq!(
            order.into_inner(),
            ["event:finished".to_string(), "background:2".to_string()]
        );

        let stored =
            get_session_by_id(&state.db_connection.lock().unwrap(), "session-final").unwrap();
        assert_eq!(stored.laps.len(), 2);
        assert_eq!(stored.analysis_status, "queued");
    }

    #[test]
    fn empty_recordings_and_outputs_are_ignored_without_side_effects() {
        let state = finalization_state();
        let calls = Arc::new(AtomicUsize::new(0));
        for output in [
            ListenerTaskOutput {
                recorder: None,
                error: Some("connection failed".into()),
            },
            recording(0),
        ] {
            let notify_calls = Arc::clone(&calls);
            let background_calls = Arc::clone(&calls);
            assert!(finalize_listener_output_with_dependencies(
                &state,
                output,
                Utc.with_ymd_and_hms(2026, 1, 1, 12, 5, 0).unwrap(),
                move |_| {
                    notify_calls.fetch_add(1, Ordering::SeqCst);
                    Ok::<_, String>(())
                },
                move |_| {
                    background_calls.fetch_add(1, Ordering::SeqCst);
                },
            )
            .unwrap()
            .is_none());
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn identity_and_persistence_failures_do_not_notify_or_start_background_work() {
        let state = finalization_state();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut missing_identity = recording(1);
        missing_identity.recorder.as_mut().unwrap().identity = None;

        for output in [missing_identity, {
            let mut unknown_game = recording(1);
            unknown_game
                .recorder
                .as_mut()
                .unwrap()
                .identity
                .as_mut()
                .unwrap()
                .game_abbreviation = "UNKNOWN".into();
            unknown_game
        }] {
            let notify_calls = Arc::clone(&calls);
            let background_calls = Arc::clone(&calls);
            assert!(finalize_listener_output_with_dependencies(
                &state,
                output,
                Utc.with_ymd_and_hms(2026, 1, 1, 12, 5, 0).unwrap(),
                move |_| {
                    notify_calls.fetch_add(1, Ordering::SeqCst);
                    Ok::<_, String>(())
                },
                move |_| {
                    background_calls.fetch_add(1, Ordering::SeqCst);
                },
            )
            .is_err());
        }

        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let stored: i64 = state
            .db_connection
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stored, 0);
    }

    #[test]
    fn duplicate_finalization_notifies_only_after_the_successful_commit() {
        let state = finalization_state();
        let notifications = Arc::new(AtomicUsize::new(0));
        let first_notifications = Arc::clone(&notifications);
        finalize_listener_output_with_dependencies(
            &state,
            recording(1),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 5, 0).unwrap(),
            move |_| {
                first_notifications.fetch_add(1, Ordering::SeqCst);
                Ok::<_, String>(())
            },
            |_| {},
        )
        .unwrap();

        let second_notifications = Arc::clone(&notifications);
        assert!(finalize_listener_output_with_dependencies(
            &state,
            recording(1),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 5, 0).unwrap(),
            move |_| {
                second_notifications.fetch_add(1, Ordering::SeqCst);
                Ok::<_, String>(())
            },
            |_| {},
        )
        .is_err());
        assert_eq!(notifications.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn poisoned_database_lock_does_not_notify_or_start_background_work() {
        let state = finalization_state();
        let connection = Arc::clone(&state.db_connection);
        let _ = std::thread::spawn(move || {
            let _guard = connection.lock().unwrap();
            panic!("poison database lock");
        })
        .join();

        let calls = Arc::new(AtomicUsize::new(0));
        let notify_calls = Arc::clone(&calls);
        let background_calls = Arc::clone(&calls);
        let error = finalize_listener_output_with_dependencies(
            &state,
            recording(1),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 5, 0).unwrap(),
            move |_| {
                notify_calls.fetch_add(1, Ordering::SeqCst);
                Ok::<_, String>(())
            },
            move |_| {
                background_calls.fetch_add(1, Ordering::SeqCst);
            },
        )
        .unwrap_err();

        assert!(error.contains("poison"));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
