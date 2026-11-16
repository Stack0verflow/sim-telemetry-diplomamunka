/**
 * Test support utilities for creating database connections and sample data.
 */
use rusqlite::Connection;
use std::sync::{Arc, Mutex};

use crate::structs::{
    AppState, Lap, Session, Setup, SetupValueWithoutId, TrainingPlan, TrainingWeek, Workout,
};

/**
 * Creates an `AppState` instance with the provided database connection.
 *
 * # Arguments
 * * `connection` - The SQLite database connection to be used by the `AppState` instance.
 *
 * # Returns
 * An `AppState` instance initialized with the provided database connection.
 */
pub(crate) fn state_with_connection(connection: Connection) -> AppState {
    AppState {
        db_connection: Arc::new(Mutex::new(connection)),
        telemetry: Default::default(),
    }
}

/**
 * Creates an in-memory SQLite database connection with the necessary schema.
 *
 * # Returns
 * An in-memory SQLite database connection with the necessary schema.
 */
pub(crate) fn database_with_connection() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(
        "CREATE TABLE games (id TEXT PRIMARY KEY, name TEXT, abbreviation TEXT, location TEXT, is_auto_detected INTEGER, version TEXT);
         INSERT INTO games VALUES ('game-1', 'Assetto Corsa Competizione', 'ACC', NULL, 0, NULL);
         CREATE TABLE cars (id TEXT PRIMARY KEY, name TEXT, class TEXT);
         INSERT INTO cars VALUES ('car-1', 'GT3 Car', 'GT3');
         INSERT INTO cars VALUES ('car-2', 'GT4 Car', 'GT4');
         CREATE TABLE sessions (
             id TEXT PRIMARY KEY, user_id TEXT, game_id TEXT, layout_id TEXT, car_id TEXT,
             status TEXT, length INTEGER, session_type TEXT, is_online INTEGER, started_at TEXT,
             ended_at TEXT, conditions TEXT, average_temperature REAL, analysis_status TEXT,
             analysis_generated_at TEXT, reference_lap_id TEXT, analysis_metrics TEXT, analysis_feedback TEXT,
             is_synced INTEGER, sync_excluded INTEGER, sync_owner_id TEXT, server_is_public INTEGER,
             last_synced_metadata_hash TEXT, needs_setup_link_refresh INTEGER
         );
         CREATE TABLE session_ai_analyses (
             session_id TEXT PRIMARY KEY, status TEXT NOT NULL, generation_id TEXT NOT NULL,
             runtime_request_id TEXT, output_json TEXT, error_json TEXT,
             model_id TEXT NOT NULL, model_revision TEXT NOT NULL, model_sha256 TEXT,
             quantization TEXT, prompt_version TEXT NOT NULL, reasoning_mode TEXT,
             sampling_seed INTEGER,
             requested_at TEXT NOT NULL, completed_at TEXT, latency_ms INTEGER,
             load_duration_ms INTEGER, generation_duration_ms INTEGER, prompt_tokens INTEGER,
             completion_tokens INTEGER,
             FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
         );
         CREATE TABLE laps (
             id TEXT PRIMARY KEY, session_id TEXT, lap_number INTEGER, lap_time INTEGER,
             sector1_time INTEGER, sector2_time INTEGER, sector3_time INTEGER, is_valid INTEGER,
             setup_id TEXT, track_conditions TEXT, weather TEXT, air_temperature REAL,
             track_temperature REAL, grip_level TEXT, rubber_level REAL, wind_speed REAL,
             wind_direction TEXT
         );
         CREATE TABLE setups (
             id TEXT PRIMARY KEY, name TEXT, user_id TEXT, game_id TEXT, track_id TEXT, car_id TEXT,
             conditions TEXT, source_path TEXT, values_hash TEXT, created_at TEXT,
             last_updated_at TEXT, is_synced INTEGER, sync_excluded INTEGER,
             sync_owner_id TEXT, server_is_public INTEGER
         );
         CREATE TABLE setup_values (
             setup_id TEXT, category TEXT, key TEXT, value REAL, additional_value TEXT, unit TEXT,
             PRIMARY KEY (setup_id, category, key)
         );
         CREATE UNIQUE INDEX idx_setups_unique_source_path ON setups(source_path);
         CREATE INDEX idx_setups_values_lookup ON setups(game_id, track_id, car_id, values_hash);
         CREATE TABLE training_plans (
             id TEXT PRIMARY KEY, user_id TEXT, game_id TEXT, car_class TEXT, focus_metric_id TEXT,
             focus_metric_baseline_score INTEGER, focus_metric_final_score INTEGER,
             is_result_seen INTEGER, name TEXT, description TEXT, status TEXT, created_at TEXT,
             last_updated_at TEXT, started_at TEXT, ended_at TEXT
         );
         CREATE TABLE training_plan_ai_enhancements (
             training_plan_id TEXT PRIMARY KEY, status TEXT NOT NULL, generation_id TEXT NOT NULL,
             runtime_request_id TEXT, output_json TEXT, error_json TEXT,
             model_id TEXT NOT NULL, model_revision TEXT NOT NULL, model_sha256 TEXT,
             quantization TEXT, prompt_version TEXT NOT NULL, reasoning_mode TEXT,
             sampling_seed INTEGER,
             requested_at TEXT NOT NULL, completed_at TEXT, latency_ms INTEGER,
             load_duration_ms INTEGER, generation_duration_ms INTEGER, prompt_tokens INTEGER,
             completion_tokens INTEGER,
             FOREIGN KEY(training_plan_id) REFERENCES training_plans(id) ON DELETE CASCADE
         );
         CREATE TABLE training_weeks (
             id TEXT PRIMARY KEY, training_id TEXT, week_number INTEGER, name TEXT, description TEXT,
             status TEXT, scheduled_start_date TEXT, scheduled_end_date TEXT, last_updated_at TEXT,
             started_at TEXT, ended_at TEXT
         );
         CREATE TABLE workouts (
             id TEXT PRIMARY KEY, training_week_id TEXT, order_number INTEGER, name TEXT,
             description TEXT, duration INTEGER, layout_id TEXT, status TEXT, last_updated_at TEXT,
             started_at TEXT, ended_at TEXT
         );
         CREATE TABLE daily_challenges (
             id TEXT PRIMARY KEY, name TEXT, description TEXT, type TEXT, layout_id TEXT,
             target_value INTEGER, current_value INTEGER, last_updated_at TEXT
         );"
    ).unwrap();

    connection
}

/**
 * Creates a `Lap` instance with the provided parameters.
 *
 * # Arguments
 * * `id` - The ID of the lap.
 * * `session_id` - The ID of the session to which the lap belongs.
 *
 * # Returns
 * A `Lap` instance with the specified ID and session ID and default values for other fields.
 */
pub(crate) fn make_lap(id: &str, session_id: &str) -> Lap {
    Lap {
        id: id.into(),
        session_id: session_id.into(),
        lap_number: 1,
        lap_time: 90_000,
        sector1_time: 30_000,
        sector2_time: 30_000,
        sector3_time: 30_000,
        is_valid: true,
        setup_id: None,
        track_conditions: "dry".into(),
        weather: "clear".into(),
        air_temperature: 20.0,
        track_temperature: 30.0,
        grip_level: "optimal".into(),
        rubber_level: 1.0,
        wind_speed: 0.0,
        wind_direction: "north".into(),
    }
}

/**
 * Creates a `Session` instance for with the provided parameters.
 *
 * # Arguments
 * * `id` - The ID of the session.
 * * `ended_at` - The end time of the session.
 *
 * # Returns
 * A `Session` instance with the specified ID and end time and default values for other fields.
 */
pub(crate) fn make_session(id: &str, ended_at: &str) -> Session {
    Session {
        id: id.into(),
        user_id: None,
        game_id: "game-1".into(),
        layout_id: "layout-1".into(),
        car_id: "car-1".into(),
        status: "finished".into(),
        length: 600,
        session_type: "practice".into(),
        is_online: false,
        started_at: "2026-01-01".into(),
        ended_at: ended_at.into(),
        conditions: "dry".into(),
        average_temperature: 21.0,
        analysis_status: "completed".into(),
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
    }
}

/**
 * Creates a `Setup` instance with the provided parameters.
 *
 * # Arguments
 * * `id` - The ID of the setup.
 * * `car_id` - The ID of the car associated with the setup, if any.
 *
 * # Returns
 * A `Setup` instance with the specified ID and car ID and default values for other fields.
 */
pub(crate) fn make_setup(id: &str, car_id: Option<&str>) -> Setup {
    Setup {
        id: id.into(),
        name: "Dry setup".into(),
        user_id: None,
        game_id: "game-1".into(),
        track_id: "track-1".into(),
        car_id: car_id.map(str::to_string),
        conditions: "dry".into(),
        created_at: "2026-01-01".into(),
        last_updated_at: "2026-01-02".into(),
        is_synced: false,
        sync_excluded: false,
        sync_owner_id: None,
        server_is_public: None,
        source_path: format!("{id}.json"),
        values_hash: "hash-1".into(),
        values: vec![SetupValueWithoutId {
            category: "tyres".into(),
            key: "pressure".into(),
            value: 25.5,
            additional_value: None,
            unit: Some("psi".into()),
        }],
    }
}

/**
 * Creates a `TrainingPlan` instance with the provided ID.
 *
 * # Arguments
 * * `id` - The ID of the training plan.
 *
 * # Returns
 * A `TrainingPlan` instance with the specified ID and default values for other fields.
 */
pub(crate) fn make_training_plan(id: &str) -> TrainingPlan {
    TrainingPlan {
        id: id.into(),
        user_id: None,
        game_id: "game-1".into(),
        car_class: "GT3".into(),
        focus_metric_id: "pace_consistency".into(),
        focus_metric_baseline_score: None,
        focus_metric_final_score: None,
        is_result_seen: false,
        name: "Practice pace".into(),
        description: None,
        status: "not started".into(),
        created_at: "2026-01-01".into(),
        last_updated_at: None,
        started_at: None,
        ended_at: None,
    }
}

/**
 * Creates a `TrainingWeek` instance with the provided parameters.
 *
 * # Arguments
 * * `id` - The ID of the training week.
 * * `training_id` - The ID of the training plan associated with the week.
 *
 * # Returns
 * A `TrainingWeek` instance with the specified ID and training ID and default values for other fields.
 */
pub(crate) fn make_training_week(id: &str, training_id: &str) -> TrainingWeek {
    TrainingWeek {
        id: id.into(),
        training_id: training_id.into(),
        week_number: 1,
        name: "Week 1".into(),
        description: None,
        status: "not started".into(),
        scheduled_start_date: "2026-01-01".into(),
        scheduled_end_date: "2026-01-07".into(),
        last_updated_at: None,
        started_at: None,
        ended_at: None,
    }
}

/**
 * Creates a `Workout` instance with the provided parameters.
 *
 * # Arguments
 * * `id` - The ID of the workout.
 * * `training_week_id` - The ID of the training week associated with the workout.
 *
 * # Returns
 * A `Workout` instance with the specified ID and training week ID and default values for other fields.
 */
pub(crate) fn make_workout(id: &str, training_week_id: &str) -> Workout {
    Workout {
        id: id.into(),
        training_week_id: training_week_id.into(),
        order_number: 1,
        name: "Run laps".into(),
        description: None,
        duration: 20,
        layout_id: Some("layout-1".into()),
        status: "not started".into(),
        last_updated_at: None,
        started_at: None,
        ended_at: None,
    }
}
