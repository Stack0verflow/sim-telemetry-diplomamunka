use chrono::Utc;
use tauri::{AppHandle, Manager};
use rusqlite::Connection;

use crate::seed::{cars::CARS, games::GAMES, track_layouts::TRACK_LAYOUTS, tracks::TRACKS};
use crate::structs::AiErrorDetails;

pub fn init_database(app_handle: &AppHandle) -> Result<Connection, String> {
    let dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?;

    let db_dir = dir.join("database");

    // create the database directory if it doesn't exist
    std::fs::create_dir_all(&db_dir)
        .map_err(|e| e.to_string())?;

    let db_path = db_dir.join("sim_telemetry.db");

    // open or create the database if it doesn't exist
    let conn = Connection::open(db_path)
        .map_err(|e| e.to_string())?;

    // enable foreign key support in SQLite
    conn.execute("PRAGMA foreign_keys = ON;", [])
        .map_err(|e| e.to_string())?;

    // run migrations to create tables and set up the database schema
    run_migrations(&conn)?;

    // pending requests cannot survive an application restart, so preserve the
    // deterministic data and expose typed failures instead of leaving the UI stuck
    recover_orphaned_training_plan_ai_enhancements(&conn)?;
    recover_orphaned_session_ai_analyses(&conn)?;

    // run seeding to populate the database with initial data
    run_seeding(&conn)?;

    Ok(conn)
}

fn run_migrations(conn: &Connection) -> Result<(), String> {
    let sql = "
        CREATE TABLE IF NOT EXISTS users (
            id BLOB PRIMARY KEY,
            name TEXT NOT NULL,
            created_at TEXT NOT NULL,
            last_updated_at TEXT NOT NULL,
            launch_on_system_startup INTEGER NOT NULL DEFAULT 0,
            launch_in_background_on_system_startup INTEGER NOT NULL DEFAULT 0,
            minimize_to_system_tray INTEGER NOT NULL DEFAULT 1,
            enable_sound_effects INTEGER NOT NULL DEFAULT 1,
            unit TEXT NOT NULL DEFAULT 'metric',
            language TEXT NOT NULL DEFAULT 'en',
            theme TEXT NOT NULL DEFAULT 'dark',
            accent_color TEXT NOT NULL,
            font_size INTEGER NOT NULL DEFAULT 18,
            show_animations INTEGER NOT NULL DEFAULT 1,
            show_confidence_on_analysis INTEGER NOT NULL DEFAULT 1,
            auto_detect_games INTEGER NOT NULL DEFAULT 1,
            default_udp_port INTEGER NOT NULL DEFAULT 20777,
            default_sampling_rate TEXT NOT NULL DEFAULT 'medium',
            session_auto_start INTEGER NOT NULL DEFAULT 0,
            feedback_detail_level TEXT NOT NULL DEFAULT 'detailed',
            coaching_style TEXT NOT NULL DEFAULT 'balanced',
            training_plan_intensity TEXT NOT NULL DEFAULT 'medium',
            enable_hardware_acceleration INTEGER NOT NULL DEFAULT 1,
            auto_sync_sessions INTEGER NOT NULL DEFAULT 0,
            session_sync_mode TEXT NOT NULL DEFAULT 'after_session',
            synced_session_visibility TEXT NOT NULL DEFAULT 'private',
            auto_sync_setups INTEGER NOT NULL DEFAULT 0,
            synced_setup_visibility TEXT NOT NULL DEFAULT 'private'
        );
        CREATE TABLE IF NOT EXISTS games (
            id BLOB PRIMARY KEY,
            name TEXT UNIQUE NOT NULL,
            abbreviation TEXT UNIQUE NOT NULL,
            location TEXT,
            is_auto_detected INTEGER NOT NULL DEFAULT 0,
            version TEXT
        );
        CREATE TABLE IF NOT EXISTS tracks (
            id BLOB PRIMARY KEY,
            name TEXT UNIQUE NOT NULL,
            abbreviation TEXT UNIQUE NOT NULL,
            is_clockwise INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS track_layouts (
            id BLOB PRIMARY KEY,
            track_id BLOB NOT NULL,
            name TEXT NOT NULL,
            length INTEGER NOT NULL,
            turns INTEGER NOT NULL,
            FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS cars (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            class TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS setups (
            id BLOB PRIMARY KEY,
            name TEXT NOT NULL,
            user_id BLOB,
            game_id BLOB NOT NULL,
            track_id BLOB NOT NULL,
            car_id TEXT,
            conditions TEXT NOT NULL,
            source_path TEXT NOT NULL,
            values_hash TEXT NOT NULL,
            created_at TEXT NOT NULL,
            last_updated_at TEXT NOT NULL,
            is_synced INTEGER NOT NULL DEFAULT 0,
            sync_excluded INTEGER NOT NULL DEFAULT 0,
            sync_owner_id TEXT,
            server_is_public INTEGER,
            FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE SET NULL,
            FOREIGN KEY(game_id) REFERENCES games(id) ON DELETE CASCADE,
            FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE,
            FOREIGN KEY(car_id) REFERENCES cars(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS setup_values (
            setup_id BLOB NOT NULL,
            category TEXT NOT NULL,
            key TEXT NOT NULL,
            value REAL NOT NULL,
            additional_value TEXT,
            unit TEXT,
            PRIMARY KEY(setup_id, category, key),
            FOREIGN KEY(setup_id) REFERENCES setups(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS sessions (
            id BLOB PRIMARY KEY,
            user_id BLOB,
            game_id BLOB NOT NULL,
            layout_id BLOB NOT NULL,
            car_id TEXT NOT NULL,
            status TEXT NOT NULL,
            length INTEGER NOT NULL,
            session_type TEXT NOT NULL,
            is_online INTEGER NOT NULL DEFAULT 0,
            started_at TEXT NOT NULL,
            ended_at TEXT NOT NULL,
            conditions TEXT NOT NULL,
            average_temperature REAL NOT NULL,
            analysis_status TEXT NOT NULL,
            analysis_generated_at TEXT,
            reference_lap_id BLOB,
            analysis_metrics TEXT NOT NULL,
            analysis_feedback TEXT NOT NULL,
            is_synced INTEGER NOT NULL DEFAULT 0,
            sync_excluded INTEGER NOT NULL DEFAULT 0,
            sync_owner_id TEXT,
            server_is_public INTEGER,
            last_synced_metadata_hash TEXT,
            needs_setup_link_refresh INTEGER NOT NULL DEFAULT 0,
            FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE SET NULL,
            FOREIGN KEY(game_id) REFERENCES games(id) ON DELETE CASCADE,
            FOREIGN KEY(layout_id) REFERENCES track_layouts(id) ON DELETE CASCADE,
            FOREIGN KEY(car_id) REFERENCES cars(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS session_ai_analyses (
            session_id BLOB PRIMARY KEY,
            status TEXT NOT NULL CHECK(status IN ('pending', 'completed', 'failed', 'not_available')),
            generation_id TEXT NOT NULL,
            runtime_request_id TEXT,
            output_json TEXT,
            error_json TEXT,
            model_id TEXT NOT NULL,
            model_revision TEXT NOT NULL,
            prompt_version TEXT NOT NULL,
            requested_at TEXT NOT NULL,
            completed_at TEXT,
            latency_ms INTEGER,
            load_duration_ms INTEGER,
            generation_duration_ms INTEGER,
            prompt_tokens INTEGER,
            completion_tokens INTEGER,
            FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS laps (
            id BLOB PRIMARY KEY,
            session_id BLOB NOT NULL,
            lap_number INTEGER NOT NULL,
            lap_time INTEGER NOT NULL,
            sector1_time INTEGER NOT NULL,
            sector2_time INTEGER NOT NULL,
            sector3_time INTEGER NOT NULL,
            is_valid INTEGER NOT NULL DEFAULT 1,
            setup_id BLOB,
            track_conditions TEXT NOT NULL,
            weather TEXT NOT NULL,
            air_temperature REAL NOT NULL,
            track_temperature REAL NOT NULL,
            grip_level TEXT NOT NULL,
            rubber_level REAL NOT NULL,
            wind_speed REAL NOT NULL,
            wind_direction TEXT NOT NULL,
            FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE,
            FOREIGN KEY(setup_id) REFERENCES setups(id) ON DELETE SET NULL
        );
        CREATE TABLE IF NOT EXISTS training_plans (
            id BLOB PRIMARY KEY,
            user_id BLOB,
            game_id BLOB NOT NULL,
            car_class TEXT NOT NULL,
            focus_metric_id TEXT NOT NULL,
            focus_metric_baseline_score INTEGER,
            focus_metric_final_score INTEGER,
            is_result_seen INTEGER NOT NULL DEFAULT 0,
            name TEXT NOT NULL,
            description TEXT,
            status TEXT NOT NULL,
            created_at TEXT NOT NULL,
            last_updated_at TEXT NOT NULL,
            started_at TEXT,
            ended_at TEXT,
            FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE SET NULL,
            FOREIGN KEY(game_id) REFERENCES games(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS training_plan_ai_enhancements (
            training_plan_id BLOB PRIMARY KEY,
            status TEXT NOT NULL CHECK(status IN ('pending', 'completed', 'failed', 'not_available', 'cancelled')),
            generation_id TEXT NOT NULL,
            runtime_request_id TEXT,
            output_json TEXT,
            error_json TEXT,
            model_id TEXT NOT NULL,
            model_revision TEXT NOT NULL,
            prompt_version TEXT NOT NULL,
            requested_at TEXT NOT NULL,
            completed_at TEXT,
            latency_ms INTEGER,
            load_duration_ms INTEGER,
            generation_duration_ms INTEGER,
            prompt_tokens INTEGER,
            completion_tokens INTEGER,
            FOREIGN KEY(training_plan_id) REFERENCES training_plans(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS training_weeks (
            id BLOB PRIMARY KEY,
            training_id BLOB NOT NULL,
            week_number INTEGER NOT NULL,
            name TEXT NOT NULL,
            description TEXT,
            status TEXT NOT NULL,
            scheduled_start_date TEXT NOT NULL,
            scheduled_end_date TEXT NOT NULL,
            last_updated_at TEXT NOT NULL,
            started_at TEXT,
            ended_at TEXT,
            FOREIGN KEY(training_id) REFERENCES training_plans(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS workouts (
            id BLOB PRIMARY KEY,
            training_week_id BLOB NOT NULL,
            order_number INTEGER NOT NULL,
            name TEXT NOT NULL,
            description TEXT,
            duration INTEGER NOT NULL,
            layout_id BLOB,
            status TEXT NOT NULL,
            last_updated_at TEXT,
            started_at TEXT,
            ended_at TEXT,
            FOREIGN KEY(training_week_id) REFERENCES training_weeks(id) ON DELETE CASCADE,
            FOREIGN KEY(layout_id) REFERENCES track_layouts(id) ON DELETE SET NULL
        );
        CREATE TABLE IF NOT EXISTS daily_challenges (
            id BLOB PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL,
            type TEXT NOT NULL,
            layout_id BLOB,
            target_value INTEGER NOT NULL,
            current_value INTEGER NOT NULL,
            last_updated_at TEXT,
            FOREIGN KEY(layout_id) REFERENCES track_layouts(id) ON DELETE SET NULL
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_setups_unique_source_path
        ON setups(source_path);
        CREATE INDEX IF NOT EXISTS idx_setups_values_lookup
        ON setups(game_id, track_id, car_id, values_hash);
        CREATE UNIQUE INDEX IF NOT EXISTS idx_training_plans_active_game_class
        ON training_plans(game_id, car_class)
        WHERE status IN ('not started', 'in progress');
    ";

    conn.execute_batch(sql)
        .map_err(|e| e.to_string())?;

    Ok(())
}

/**
 * Recovers orphaned training plan AI enhancements by marking them as failed.
 *
 * Updates all training plan AI enhancements with a status of `pending` by setting them
 * to `failed` and records an error message indicating that the AI personalization was
 * interrupted before it could complete.
 *
 * # Returns
 * The number of rows affected, or an error if the operation fails.
 */
pub(crate) fn recover_orphaned_training_plan_ai_enhancements(
    conn: &Connection,
) -> Result<usize, String> {
    let error_json = serde_json::to_string(&AiErrorDetails {
        code: "interrupted".to_string(),
        message: "AI personalization was interrupted before it completed.".to_string(),
        retryable: true,
    })
    .map_err(|e| e.to_string())?;

    conn.execute(
        "UPDATE training_plan_ai_enhancements
         SET status = 'failed', error_json = ?1, completed_at = ?2
         WHERE status = 'pending'",
        rusqlite::params![error_json, Utc::now().to_rfc3339()],
    )
    .map_err(|e| e.to_string())
}

/**
 * Recovers orphaned session analysis AI enhancements by marking them as failed.
 *
 * Updates all session AI analyses with a status of `pending` by setting them to
 * `failed` and records an error message indicating that the AI interpretation was
 * interrupted before it could complete.
 *
 * # Returns
 * The number of rows affected, or an error if the operation fails.
 */
pub(crate) fn recover_orphaned_session_ai_analyses(
    conn: &Connection,
) -> Result<usize, String> {
    let error_json = serde_json::to_string(&AiErrorDetails {
        code: "interrupted".to_string(),
        message: "AI interpretation was interrupted before it completed.".to_string(),
        retryable: true,
    })
    .map_err(|e| e.to_string())?;

    conn.execute(
        "UPDATE session_ai_analyses
         SET status = 'failed', error_json = ?1, completed_at = ?2
         WHERE status = 'pending'",
        rusqlite::params![error_json, Utc::now().to_rfc3339()],
    )
    .map_err(|e| e.to_string())
}

fn run_seeding(conn: &Connection) -> Result<(), String> {
    // insert seed games into the database if they don't already exist
    for game in GAMES {
        conn.execute(
            "INSERT OR IGNORE INTO games (id, name, abbreviation)
                VALUES (?1, ?2, ?3)",
            (
                game.id,
                game.name,
                game.abbreviation,
            )
        )
        .map_err(|e| e.to_string())?;
    }

    // insert seed tracks into the database if they don't already exist
    for track in TRACKS {
        conn.execute(
            "INSERT OR IGNORE INTO tracks (id, name, abbreviation, is_clockwise)
                VALUES (?1, ?2, ?3, ?4)",
            (
                track.id,
                track.name,
                track.abbreviation,
                i32::from(track.is_clockwise),
            )
        )
        .map_err(|e| e.to_string())?;
    }

    // insert seed track layouts into the database if they don't already exist
    for layout in TRACK_LAYOUTS {
        conn.execute(
            "INSERT OR IGNORE INTO track_layouts (id, track_id, name, length, turns)
                VALUES (?1, ?2, ?3, ?4, ?5)",
            (
                layout.id,
                layout.track_id,
                layout.name,
                layout.length,
                layout.turns,
            )
        )
        .map_err(|e| e.to_string())?;
    }

    // insert seed cars into the database if they don't already exist
    for car in CARS {
        conn.execute(
            "INSERT OR IGNORE INTO cars (id, name, class)
                VALUES (?1, ?2, ?3)",
            (
                car.id,
                car.name,
                car.class,
            )
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /**
     * Returns the number of rows in the specified table.
     *
     * # Parameters
     * - `conn`: The database connection.
     * - `table`: The name of the table.
     *
     * # Returns
     * The number of rows in the table.
     */
    fn row_count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn migrations_create_the_complete_schema_and_are_idempotent() {
        let conn = Connection::open_in_memory().unwrap();

        run_migrations(&conn).unwrap();
        run_migrations(&conn).unwrap();

        for table in [
            "users",
            "games",
            "tracks",
            "track_layouts",
            "cars",
            "setups",
            "setup_values",
            "sessions",
            "session_ai_analyses",
            "laps",
            "training_plans",
            "training_plan_ai_enhancements",
            "training_weeks",
            "workouts",
            "daily_challenges",
        ] {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "missing table {table}");
        }

        for index in [
            "idx_setups_unique_source_path",
            "idx_setups_values_lookup",
            "idx_training_plans_active_game_class",
        ] {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = ?1)",
                    [index],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "missing index {index}");
        }

        let user_columns = conn
            .prepare("PRAGMA table_info(users)")
            .unwrap()
            .query_map([], |row| {
                Ok((row.get::<_, String>(1)?, row.get::<_, Option<String>>(4)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        for (column, expected_default) in [
            ("auto_sync_sessions", "0"),
            ("session_sync_mode", "'after_session'"),
            ("synced_session_visibility", "'private'"),
        ] {
            let actual_default = user_columns
                .iter()
                .find_map(|(name, default)| (name == column).then_some(default.as_deref()))
                .flatten();

            assert_eq!(actual_default, Some(expected_default));
        }

        let session_columns = conn
            .prepare("PRAGMA table_info(sessions)")
            .unwrap()
            .query_map([], |row| {
                Ok((row.get::<_, String>(1)?, row.get::<_, Option<String>>(4)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        for (column, expected_default) in [
            ("is_synced", Some("0")),
            ("sync_excluded", Some("0")),
            ("sync_owner_id", None),
            ("server_is_public", None),
            ("last_synced_metadata_hash", None),
            ("needs_setup_link_refresh", Some("0")),
        ] {
            let actual_default = session_columns
                .iter()
                .find(|(name, _)| name == column)
                .unwrap_or_else(|| panic!("missing sessions column {column}"))
                .1
                .as_deref();

            assert_eq!(actual_default, expected_default);
        }
    }

    #[test]
    fn training_plan_ai_migration_supports_old_databases_cascade_and_recovery() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE training_plans (
                id BLOB PRIMARY KEY, user_id BLOB, game_id BLOB NOT NULL,
                car_class TEXT NOT NULL, focus_metric_id TEXT NOT NULL,
                focus_metric_baseline_score INTEGER, focus_metric_final_score INTEGER,
                is_result_seen INTEGER NOT NULL DEFAULT 0, name TEXT NOT NULL,
                description TEXT, status TEXT NOT NULL, created_at TEXT NOT NULL,
                last_updated_at TEXT NOT NULL, started_at TEXT, ended_at TEXT
             );",
        )
        .unwrap();

        run_migrations(&conn).unwrap();
        run_migrations(&conn).unwrap();
        conn.execute(
            "INSERT INTO training_plans (
                id, game_id, car_class, focus_metric_id, name, status,
                created_at, last_updated_at
             ) VALUES ('plan-1', 'game-1', 'GT3', 'pace_consistency', 'Plan',
                       'not started', '2026-01-01', '2026-01-01')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO training_plan_ai_enhancements (
                training_plan_id, status, generation_id, model_id, model_revision,
                prompt_version, requested_at
             ) VALUES ('plan-1', 'pending', 'generation-1', 'model-1', 'revision-1',
                       'training_plan.v1', '2026-01-01')",
            [],
        )
        .unwrap();

        assert_eq!(recover_orphaned_training_plan_ai_enhancements(&conn).unwrap(), 1);
        let (status, error_json): (String, String) = conn
            .query_row(
                "SELECT status, error_json FROM training_plan_ai_enhancements WHERE training_plan_id = 'plan-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "failed");
        let error: AiErrorDetails = serde_json::from_str(&error_json).unwrap();
        assert_eq!(error.code, "interrupted");

        conn.execute("DELETE FROM training_plans WHERE id = 'plan-1'", [])
            .unwrap();
        assert_eq!(row_count(&conn, "training_plan_ai_enhancements"), 0);
    }

    #[test]
    fn session_ai_migration_supports_old_databases_cascade_and_recovery() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE sessions (id BLOB PRIMARY KEY);",
        )
        .unwrap();

        run_migrations(&conn).unwrap();
        run_migrations(&conn).unwrap();
        conn.execute("INSERT INTO sessions (id) VALUES ('session-1')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO session_ai_analyses (
                session_id, status, generation_id, model_id, model_revision,
                prompt_version, requested_at
             ) VALUES ('session-1', 'pending', 'generation-1', 'model-1',
                       'revision-1', 'analysis.v1', '2026-01-01')",
            [],
        )
        .unwrap();

        assert_eq!(recover_orphaned_session_ai_analyses(&conn).unwrap(), 1);
        let (status, error_json): (String, String) = conn
            .query_row(
                "SELECT status, error_json FROM session_ai_analyses WHERE session_id = 'session-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "failed");
        let error: AiErrorDetails = serde_json::from_str(&error_json).unwrap();
        assert_eq!(error.code, "interrupted");
        assert!(error.retryable);

        conn.execute("DELETE FROM sessions WHERE id = 'session-1'", [])
            .unwrap();
        assert_eq!(row_count(&conn, "session_ai_analyses"), 0);
    }

    #[test]
    fn seeding_populates_every_seed_collection_and_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();

        run_migrations(&conn).unwrap();
        run_seeding(&conn).unwrap();
        run_seeding(&conn).unwrap();

        assert_eq!(row_count(&conn, "games"), GAMES.len() as i64);
        assert_eq!(row_count(&conn, "tracks"), TRACKS.len() as i64);
        assert_eq!(
            row_count(&conn, "track_layouts"),
            TRACK_LAYOUTS.len() as i64
        );
        assert_eq!(row_count(&conn, "cars"), CARS.len() as i64);

        let abbreviation: String = conn
            .query_row(
                "SELECT abbreviation FROM games WHERE id = ?1",
                [GAMES[0].id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(abbreviation, GAMES[0].abbreviation);
    }

    #[test]
    fn migrations_and_seeding_report_database_errors() {
        let conn = Connection::open_in_memory().unwrap();

        conn
            .execute("CREATE TABLE setups (unexpected TEXT)", [])
            .unwrap();

        let error = run_migrations(&conn).unwrap_err();
        assert!(error.contains("no such column: source_path"));

        for table in ["games", "tracks", "track_layouts", "cars"] {
            let seed_conn = Connection::open_in_memory().unwrap();

            run_migrations(&seed_conn).unwrap();

            seed_conn
                .execute(&format!("DROP TABLE {table}"), [])
                .unwrap();

            let error = run_seeding(&seed_conn).unwrap_err();
            assert!(error.contains(&format!("no such table: {table}")));
        }
    }
}
