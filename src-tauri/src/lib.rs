mod ai_chat;
mod analysis;
mod corner_maps;
mod database;
#[cfg(feature = "e2e")]
mod e2e_support;
mod game_launch;
mod local_ai;
mod local_model;
mod logging;
mod query;
mod seed;
mod startup;
mod structs;
mod telemetry;
mod tracking;
mod training;

#[cfg(desktop)]
mod system_tray;

use ai_chat::{cancel_ai_chat_generation, send_ai_chat_message, AiChatDataState, AiChatState};
use analysis::{reanalyze_session, retry_session_ai_analysis};
use corner_maps::{export_corner_map_record, import_corner_map_record, load_corner_map_record};
use database::{init_database, open_ai_read_database};
use local_ai::{
    cancel_local_ai_request, configure_local_ai_runtime, get_local_ai_runtime_info,
    test_local_ai_runtime, LocalAiState,
};
use local_model::{
    cancel_local_model_install, get_local_models, install_local_model, select_local_model,
    set_local_model_installation_base, uninstall_local_model, LocalModelState,
};
use query::games::{select_folder, select_game_folder};
use startup::{initialize_startup_window, set_launch_on_system_startup};
use std::sync::{Arc, Mutex};
use structs::AppState;
use tauri::Manager;
use telemetry::{load_lap_telemetry, model::TelemetryRuntime, start_session, stop_session};
use tracking::initialize_game_tracking;

#[cfg(desktop)]
use system_tray::create_system_tray;

#[tauri::command]
/**
 * Starts the specified game by its ID.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn start_game(state: tauri::State<'_, AppState>, game_id: String) -> Result<(), String> {
    game_launch::start_game(state.inner(), game_id)
}

#[tauri::command]
/**
 * Retrieves all cars from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_cars(state: tauri::State<'_, AppState>) -> Result<Vec<structs::Car>, String> {
    query::cars::get_all_cars(state.inner())
}

#[tauri::command]
/**
 * Retrieves all games from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_games(state: tauri::State<'_, AppState>) -> Result<Vec<structs::Game>, String> {
    query::games::get_all_games(state.inner())
}

#[tauri::command]
/**
 * Updates the location of the specified game in the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn update_game_location(
    state: tauri::State<'_, AppState>,
    game_id: String,
    location: String,
) -> Result<structs::Game, String> {
    query::games::update_game_location(state.inner(), game_id, location)
}

#[tauri::command]
/**
 * Retrieves all tracks from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_tracks(state: tauri::State<'_, AppState>) -> Result<Vec<structs::Track>, String> {
    query::tracks::get_all_tracks(state.inner())
}

#[tauri::command]
/**
 * Retrieves all track layouts from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_track_layouts(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<structs::TrackLayout>, String> {
    query::track_layouts::get_all_track_layouts(state.inner())
}

#[tauri::command]
/**
 * Retrieves all sessions from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_sessions(state: tauri::State<'_, AppState>) -> Result<Vec<structs::Session>, String> {
    query::sessions::get_all_sessions(state.inner())
}

#[tauri::command]
/**
 * Retrieves one session and all of its laps from a stable database snapshot.
 */
fn get_session_by_id(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<structs::Session, String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    query::sessions::get_session_by_id(&conn, &session_id)
}

#[tauri::command]
/**
 * Updates local synchronization metadata for one or more sessions atomically.
 */
fn update_session_sync_metadata(
    state: tauri::State<'_, AppState>,
    updates: Vec<structs::SessionSyncMetadataUpdate>,
) -> Result<(), String> {
    query::sessions::update_session_sync_metadata(state.inner(), updates)
}

#[tauri::command]
/**
 * Retrieves all setups from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_setups(state: tauri::State<'_, AppState>) -> Result<Vec<structs::Setup>, String> {
    query::setups::get_all_setups(state.inner())
}

#[tauri::command]
/**
 * Updates local synchronization metadata for one or more setups atomically.
 */
fn update_setup_sync_metadata(
    state: tauri::State<'_, AppState>,
    updates: Vec<structs::SetupSyncMetadataUpdate>,
) -> Result<Vec<String>, String> {
    query::setups::update_setup_sync_metadata(state.inner(), updates)
}

#[tauri::command]
/**
 * Retrieves all training plans from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_training_plans(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<structs::TrainingPlan>, String> {
    query::training::get_all_training_plans(state.inner())
}

/**
 * Retrieves all training plan AI enhancements from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
#[tauri::command]
fn get_all_training_plan_ai_enhancements(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<structs::TrainingPlanAiEnhancement>, String> {
    query::training::get_all_training_plan_ai_enhancements(state.inner())
}

/**
 * Retrieves the training plan AI enhancement by the specified training plan ID from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
#[tauri::command]
fn get_training_plan_ai_enhancement(
    state: tauri::State<'_, AppState>,
    training_plan_id: String,
) -> Result<Option<structs::TrainingPlanAiEnhancement>, String> {
    query::training::get_training_plan_ai_enhancement(state.inner(), training_plan_id)
}

/**
 * Retrieves the local AI interpretation for the given analyzed session.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
#[tauri::command]
fn get_session_ai_analysis(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Result<Option<structs::SessionAiAnalysis>, String> {
    query::session_ai::get_session_ai_analysis(state.inner(), session_id)
}

#[tauri::command]
/**
 * Retrieves all training weeks from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_training_weeks(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<structs::TrainingWeek>, String> {
    query::training::get_all_training_weeks(state.inner())
}

#[tauri::command]
/**
 * Retrieves all workouts from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_workouts(state: tauri::State<'_, AppState>) -> Result<Vec<structs::Workout>, String> {
    query::training::get_all_workouts(state.inner())
}

#[tauri::command]
/**
 * Retrieves all daily challenges from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_all_daily_challenges(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<structs::DailyChallenge>, String> {
    query::training::get_all_daily_challenges(state.inner())
}

#[tauri::command]
/**
 * Retrieves overall feedbacks for the specified game and car class from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_overall_feedbacks(
    state: tauri::State<'_, AppState>,
    game_id: String,
    car_class: String,
    feedback_detail_level: query::training::FeedbackDetailLevel,
) -> Result<structs::AnalysisFeedbackGroup, String> {
    query::training::get_overall_feedbacks(state.inner(), game_id, car_class, feedback_detail_level)
}

#[tauri::command]
/**
 * Retrieves overall scores for the specified game from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_overall_scores(
    state: tauri::State<'_, AppState>,
    game_id: String,
) -> Result<structs::OverallScores, String> {
    query::training::get_overall_scores(state.inner(), game_id)
}

#[tauri::command]
/**
 * Retrieves training plan options for the specified game and car class from the database.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn get_training_plan_options(
    state: tauri::State<'_, AppState>,
    game_id: String,
    car_class: String,
) -> Result<Vec<structs::TrainingPlanOption>, String> {
    training::get_training_plan_options(state.inner(), game_id, car_class)
}

/**
 * Generates a training plan for the specified game, car class, focus metric, coaching style and training plan intensity,
 * then spawns an AI enhancement job for the training plan.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
#[tauri::command]
fn generate_training_plan(
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    car_class: String,
    focus_metric_id: String,
    coaching_style: structs::CoachingStyle,
    training_plan_intensity: structs::TrainingIntensity,
) -> Result<structs::GeneratedTrainingPlan, String> {
    let selected = local_model::selected_model(&app_handle).map_err(|error| error.message)?;
    let (generated, ai_job) = training::generate_training_plan_with_ai_job(
        state.inner(),
        game_id,
        car_class,
        focus_metric_id,
        coaching_style,
        training_plan_intensity,
        selected.provenance(),
    )?;

    #[cfg(not(feature = "e2e"))]
    training::spawn_training_plan_ai_enhancement(app_handle, ai_job);

    // in E2E mode, we don't spawn the AI enhancement job, but we still need to keep the variables to
    // prevent unused variable warnings
    #[cfg(feature = "e2e")]
    let _ = (app_handle, ai_job);

    Ok(generated)
}

/**
 * Cancels the specified training plan and emits the AI enhancement status on success.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
#[tauri::command]
fn cancel_training_plan(
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    ai_state: tauri::State<'_, LocalAiState>,
    training_plan_id: String,
) -> Result<(), String> {
    let enhancement_cancelled = training::cancel_training_plan_with_ai(
        state.inner(),
        ai_state.inner(),
        training_plan_id.clone(),
    )?;
    if enhancement_cancelled {
        training::emit_training_plan_ai_status(
            &app_handle,
            &training_plan_id,
            structs::TrainingPlanAiStatus::Cancelled,
        );
    }

    Ok(())
}

#[tauri::command]
/**
 * Marks the result of the specified training plan as seen.
 * Extracted here to be able to call this function without Tauri's runtime, for example in testing.
 */
fn mark_training_plan_result_seen(
    state: tauri::State<'_, AppState>,
    training_plan_id: String,
) -> Result<(), String> {
    training::mark_training_plan_result_seen(state.inner(), training_plan_id)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(feature = "e2e")]
    let builder = builder
        .plugin(tauri_plugin_wdio::init())
        .plugin(tauri_plugin_wdio_webdriver::init());

    let app = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // initialize logging and keep its flush guard alive until shutdown
            let logging_guard = logging::initialize(app.handle()).map_err(std::io::Error::other)?;
            app.manage(logging_guard);

            #[cfg(desktop)]
            // we have to set the startup mechanism explicitly for macOS,
            // and LaunchAgent is the recommended way to do this
            app.handle().plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                Some(vec!["--autostart"]),
            ))?;

            #[cfg(desktop)]
            create_system_tray(app.handle())?;

            // initialize local SQLite database
            let conn = init_database(app.handle())?;

            // initialize a read-only database connection for the local AI
            let ai_read_conn = open_ai_read_database(app.handle())?;

            // set the app state
            app.manage(AppState {
                db_connection: Arc::new(Mutex::new(conn)),
                telemetry: TelemetryRuntime::default(),
            });

            // set the AI chat data state
            app.manage(AiChatDataState::new(ai_read_conn));

            // set the local model state
            app.manage(LocalModelState::default());

            // create the shared local AI runtime
            let local_ai_state =
                LocalAiState::new(app.handle().clone()).map_err(std::io::Error::other)?;
            app.manage(local_ai_state);

            // set the AI chat state
            app.manage(AiChatState::default());

            tracing::info!(
                version = env!("CARGO_PKG_VERSION"),
                "Application initialized"
            );

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_game,
            start_session,
            stop_session,
            initialize_startup_window,
            set_launch_on_system_startup,
            initialize_game_tracking,
            load_lap_telemetry,
            get_all_cars,
            get_all_games,
            select_folder,
            select_game_folder,
            update_game_location,
            get_all_tracks,
            get_all_track_layouts,
            get_all_sessions,
            get_session_by_id,
            update_session_sync_metadata,
            get_all_setups,
            update_setup_sync_metadata,
            get_all_training_plans,
            get_all_training_plan_ai_enhancements,
            get_training_plan_ai_enhancement,
            get_session_ai_analysis,
            get_all_training_weeks,
            get_all_workouts,
            get_all_daily_challenges,
            get_overall_feedbacks,
            get_overall_scores,
            get_training_plan_options,
            generate_training_plan,
            cancel_training_plan,
            mark_training_plan_result_seen,
            reanalyze_session,
            retry_session_ai_analysis,
            load_corner_map_record,
            import_corner_map_record,
            export_corner_map_record,
            get_local_models,
            select_local_model,
            set_local_model_installation_base,
            install_local_model,
            cancel_local_model_install,
            uninstall_local_model,
            get_local_ai_runtime_info,
            configure_local_ai_runtime,
            test_local_ai_runtime,
            cancel_local_ai_request,
            send_ai_chat_message,
            cancel_ai_chat_generation,
            #[cfg(feature = "e2e")]
            e2e_support::e2e_reset_fixture,
            #[cfg(feature = "e2e")]
            e2e_support::e2e_fail_next_telemetry_connection,
            #[cfg(feature = "e2e")]
            e2e_support::e2e_prepare_training_scenario,
            #[cfg(feature = "e2e")]
            e2e_support::e2e_shutdown_application
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application");

    // run the Tauri application
    app.run(|app_handle, event| {
        // if the application is exiting, shut down the local AI runtime
        if matches!(event, tauri::RunEvent::Exit) {
            tracing::info!("Application shutting down");
            app_handle.state::<LocalAiState>().shutdown();
        }
    });
}
