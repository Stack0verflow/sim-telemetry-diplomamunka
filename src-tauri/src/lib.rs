mod database;
mod query;
mod seed;
mod structs;
mod telemetry;
mod tracking;
mod utils;
mod startup;
mod analysis;
mod corner_maps;
mod training;

#[cfg(desktop)]
mod system_tray;

use database::init_database;
use query::cars::get_all_cars;
use query::games::{get_all_games, select_game_folder, update_game_location};
use query::sessions::get_all_sessions;
use query::setups::get_all_setups;
use query::track_layouts::get_all_track_layouts;
use query::tracks::get_all_tracks;
use query::training::{
    get_all_daily_challenges, get_all_training_plans, get_all_training_weeks, get_all_workouts,
    get_overall_feedbacks, get_overall_scores,
};
use std::sync::{Arc, Mutex};
use structs::AppState;
use tauri::Manager;
use telemetry::{load_lap_telemetry, start_game, start_session, stop_session};
use tracking::initialize_game_tracking;
use startup::{initialize_startup_window, set_launch_on_system_startup};
use analysis::reanalyze_session;
use corner_maps::{
    export_corner_map_record, import_corner_map_record, load_corner_map_record,
};
use training::{
    cancel_training_plan, generate_training_plan, get_training_plan_options,
    mark_training_plan_result_seen,
};

#[cfg(desktop)]
use system_tray::create_system_tray;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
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

            // set the app state
            app.manage(AppState {
                listener: Mutex::new(None),
                session: Arc::new(Mutex::new(None)),
                db_connection: Arc::new(Mutex::new(conn)),
                active_telemetry_file: Arc::new(Mutex::new(None)),
                session_type: Arc::new(Mutex::new("".to_string())),
                is_session_online: Arc::new(Mutex::new(false)),
                session_game_name: Arc::new(Mutex::new("".to_string())),
                session_track_abbreviation: Arc::new(Mutex::new("".to_string())),
                session_car_name: Arc::new(Mutex::new("".to_string())),
            });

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
            select_game_folder,
            update_game_location,
            get_all_tracks,
            get_all_track_layouts,
            get_all_sessions,
            get_all_setups,
            get_all_training_plans,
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
            load_corner_map_record,
            import_corner_map_record,
            export_corner_map_record
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
