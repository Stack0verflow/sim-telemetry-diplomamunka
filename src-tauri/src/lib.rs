mod database;
mod telemetry;
mod structs;
mod utils;
mod seed;
mod query;
mod tracking;

use std::sync::{Arc, Mutex};
use tauri::Manager;
use database::init_database;
use structs::AppState;
use telemetry::{load_session_telemetry, start_game, start_session, stop_session};
use query::cars::get_all_cars;
use query::games::get_all_games;
use query::tracks::get_all_tracks;
use query::track_layouts::get_all_track_layouts;
use query::sessions::get_all_sessions;
use query::setups::get_all_setups;
use query::training::{get_all_training_plans, get_all_training_weeks, get_all_workouts, get_all_daily_challenges, get_overall_feedbacks};
use tracking::{track_installed_games, track_local_setups};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // initialize local SQLite database
            let conn = init_database(app.handle())?;

            // track installed games
            let detected_games = track_installed_games(&conn).unwrap_or(vec![]);

            // track local setups
            if let Err(error) = track_local_setups(&conn, detected_games) {
                eprintln!("Failed to track local setups: {}", error);
            }

            // set the app state
            app.manage(AppState {
                listener: Mutex::new(None),
                session: Arc::new(Mutex::new(None)),
                db_connection: Arc::new(Mutex::new(conn)),
                current_lap_telemetry: Arc::new(Mutex::new(Vec::new())),
                session_type: Arc::new(Mutex::new("".to_string())),
                is_session_online: Arc::new(Mutex::new(false)),
                session_game_name: Arc::new(Mutex::new("".to_string())),
                session_track_abbreviation: Arc::new(Mutex::new("".to_string())),
                session_car_name: Arc::new(Mutex::new("".to_string()))
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_game,
            start_session,
            stop_session,
            load_session_telemetry,
            get_all_cars,
            get_all_games,
            get_all_tracks,
            get_all_track_layouts,
            get_all_sessions,
            get_all_setups,
            get_all_training_plans,
            get_all_training_weeks,
            get_all_workouts,
            get_all_daily_challenges,
            get_overall_feedbacks
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
