use std::fs;
use std::time::Duration;

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{
    structs::AppState,
    telemetry::{
        append_telemetry_to_file, compress_file, get_lap_telemetry_path_in_directory,
        get_telemetry_directory, model::StoredTelemetrySample,
    },
};

const PRIMARY_SESSION_ID: &str = "e2e-session-primary";
const COMPARISON_SESSION_ID: &str = "e2e-session-comparison";
const PRIMARY_SETUP_ID: &str = "e2e-setup-primary";
const COMPARISON_SETUP_ID: &str = "e2e-setup-comparison";
const TRAINING_PLAN_ID: &str = "e2e-training-plan";

// Game, track, layout and car identifiers used for E2E fixtures:
// ACC, Monza, GP layout, Aston Martin V12 Vantage GT3
const GAME_ID: &str = "333a5bc5-6cd8-409d-bff3-2e6dc696bddf";
const TRACK_ID: &str = "ae1a0c44-2df2-4335-8cba-541fa1873ddc";
const LAYOUT_ID: &str = "6dc49cc9-df54-4c36-a524-9bbd028fb821";
const CAR_ID: &str = "amr_v12_vantage_gt3";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct E2eFixtureManifest {
    primary_session_id: &'static str,
    comparison_session_id: &'static str,
    primary_setup_id: &'static str,
    comparison_setup_id: &'static str,
    training_plan_id: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct E2eTrainingScenarioManifest {
    plan_status: String,
    completed_workouts: i64,
}

/** Resets the E2E fixture by clearing telemetry data and resetting the database. */
#[tauri::command]
pub async fn e2e_reset_fixture(
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> Result<E2eFixtureManifest, String> {
    ensure_e2e_application(&app_handle)?;
    crate::telemetry::reset_connection_behavior();

    // never finalize stale synthetic output while rebuilding the fixture
    let _ = state.telemetry.stop().await?;

    let telemetry_directory = get_telemetry_directory(&app_handle)?;
    if telemetry_directory.exists() {
        fs::remove_dir_all(&telemetry_directory).map_err(|error| error.to_string())?;
    }

    {
        let mut connection = state
            .db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        reset_database(&mut connection)?;
    }

    write_telemetry_fixture(
        &telemetry_directory,
        PRIMARY_SESSION_ID,
        "e2e-lap-primary-1",
        0,
    )?;
    write_telemetry_fixture(
        &telemetry_directory,
        PRIMARY_SESSION_ID,
        "e2e-lap-primary-2",
        100,
    )?;
    write_telemetry_fixture(
        &telemetry_directory,
        COMPARISON_SESSION_ID,
        "e2e-lap-comparison-1",
        200,
    )?;
    write_telemetry_fixture(
        &telemetry_directory,
        COMPARISON_SESSION_ID,
        "e2e-lap-comparison-2",
        300,
    )?;

    Ok(E2eFixtureManifest {
        primary_session_id: PRIMARY_SESSION_ID,
        comparison_session_id: COMPARISON_SESSION_ID,
        primary_setup_id: PRIMARY_SETUP_ID,
        comparison_setup_id: COMPARISON_SETUP_ID,
        training_plan_id: TRAINING_PLAN_ID,
    })
}

/** Makes the next synthetic telemetry connection fail without affecting later attempts. */
#[tauri::command]
pub fn e2e_fail_next_telemetry_connection(app_handle: AppHandle) -> Result<(), String> {
    ensure_e2e_application(&app_handle)?;
    crate::telemetry::fail_next_connection();
    Ok(())
}

/** Selects a deterministic training state for a workflow test. */
#[tauri::command]
pub fn e2e_prepare_training_scenario(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    scenario: String,
) -> Result<E2eTrainingScenarioManifest, String> {
    ensure_e2e_application(&app_handle)?;

    let connection = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    // Apply the requested training scenario to the database:
    // - "empty": Cancels the training plan and all associated weeks, and inserts a placeholder session.
    // - "pending": Sets the training plan and weeks to in-progress, and resets workouts to not started.
    // - "nearly_complete": Keeps the plan and week in progress, marks the first workout as
    //   finished, and resets the remaining workout to not started.
    match scenario.as_str() {
        "empty" => connection.execute_batch(&format!(
            r#"
            UPDATE training_plans
            SET status = 'cancelled', last_updated_at = '2026-11-22T10:00:00Z',
                ended_at = '2026-11-22T10:00:00Z'
            WHERE id = '{TRAINING_PLAN_ID}';
            UPDATE training_weeks
            SET status = 'cancelled', last_updated_at = '2026-11-22T10:00:00Z',
                ended_at = '2026-11-22T10:00:00Z'
            WHERE training_id = '{TRAINING_PLAN_ID}';

            INSERT OR IGNORE INTO sessions (
                id, user_id, game_id, layout_id, car_id, status, length, session_type,
                is_online, started_at, ended_at, conditions, average_temperature,
                analysis_status, analysis_generated_at, reference_lap_id, analysis_metrics,
                analysis_feedback, is_synced, sync_excluded, sync_owner_id, server_is_public,
                last_synced_metadata_hash, needs_setup_link_refresh
            )
            SELECT
                'e2e-session-training', user_id, game_id, layout_id, car_id, status, length,
                session_type, is_online, '2026-11-22T09:00:00Z', '2026-11-22T09:12:00Z',
                conditions, average_temperature, analysis_status, analysis_generated_at,
                reference_lap_id, analysis_metrics, analysis_feedback, is_synced, sync_excluded,
                sync_owner_id, server_is_public, last_synced_metadata_hash,
                needs_setup_link_refresh
            FROM sessions
            WHERE id = '{PRIMARY_SESSION_ID}';
            "#
        )),
        "pending" => connection.execute_batch(&format!(
            r#"
            UPDATE training_plans
            SET status = 'in progress', focus_metric_final_score = NULL, is_result_seen = 0,
                last_updated_at = '2026-11-21T08:00:00Z', ended_at = NULL
            WHERE id = '{TRAINING_PLAN_ID}';
            UPDATE training_weeks
            SET status = 'in progress', last_updated_at = '2026-11-21T08:00:00Z',
                ended_at = NULL
            WHERE training_id = '{TRAINING_PLAN_ID}';
            UPDATE workouts
            SET status = 'not started', last_updated_at = NULL, started_at = NULL, ended_at = NULL
            WHERE training_week_id = 'e2e-training-week';
            "#
        )),
        "nearly_complete" => connection.execute_batch(&format!(
            r#"
            UPDATE training_plans
            SET status = 'in progress', focus_metric_final_score = NULL, is_result_seen = 0,
                last_updated_at = '2026-11-21T08:00:00Z', ended_at = NULL
            WHERE id = '{TRAINING_PLAN_ID}';
            UPDATE training_weeks
            SET status = 'in progress', last_updated_at = '2026-11-21T08:00:00Z',
                ended_at = NULL
            WHERE training_id = '{TRAINING_PLAN_ID}';
            UPDATE workouts
            SET status = CASE WHEN id = 'e2e-workout-complete' THEN 'finished' ELSE 'not started' END,
                last_updated_at = CASE WHEN id = 'e2e-workout-complete' THEN '2026-11-20T08:00:00Z' ELSE NULL END,
                started_at = CASE WHEN id = 'e2e-workout-complete' THEN '2026-11-20T07:30:00Z' ELSE NULL END,
                ended_at = CASE WHEN id = 'e2e-workout-complete' THEN '2026-11-20T08:00:00Z' ELSE NULL END
            WHERE training_week_id = 'e2e-training-week';
            "#
        )),
        _ => return Err(format!("Unknown E2E training scenario: {scenario}")),
    }
    .map_err(|error| error.to_string())?;

    let plan_status = connection
        .query_row(
            "SELECT status FROM training_plans WHERE id = ?1",
            [TRAINING_PLAN_ID],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let completed_workouts = connection
        .query_row(
            "SELECT COUNT(*) FROM workouts WHERE training_week_id = 'e2e-training-week' AND status = 'finished'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;

    Ok(E2eTrainingScenarioManifest {
        plan_status,
        completed_workouts,
    })
}

/** Stops only the isolated E2E application after replying to the invoking client. */
#[tauri::command]
pub fn e2e_shutdown_application(app_handle: AppHandle) -> Result<(), String> {
    ensure_e2e_application(&app_handle)?;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        app_handle.exit(0);
    });
    Ok(())
}

fn ensure_e2e_application(app_handle: &AppHandle) -> Result<(), String> {
    if app_handle.config().identifier != "com.lengyel.sim-telemetry.e2e" {
        return Err("E2E controls are only available in the isolated E2E application".into());
    }

    Ok(())
}

/** Resets the database by deleting all relevant records and reinitializing necessary entries. */
fn reset_database(connection: &mut Connection) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;

    transaction
        .execute_batch(&format!(
            r#"
            DELETE FROM training_plan_ai_enhancements;
            DELETE FROM session_ai_analyses;
            DELETE FROM daily_challenges;
            DELETE FROM workouts;
            DELETE FROM training_weeks;
            DELETE FROM training_plans;
            DELETE FROM laps;
            DELETE FROM sessions;
            DELETE FROM setup_values;
            DELETE FROM setups;
            DELETE FROM users;

            UPDATE games SET location = NULL, is_auto_detected = 0, version = NULL;
            UPDATE games SET location = 'C:/e2e/acc.exe', version = 'E2E' WHERE id = '{GAME_ID}';

            INSERT INTO setups (
                id, name, user_id, game_id, track_id, car_id, conditions, source_path,
                values_hash, created_at, last_updated_at, is_synced, sync_excluded,
                sync_owner_id, server_is_public
            ) VALUES
                ('{PRIMARY_SETUP_ID}', 'Barcelona Race Setup', NULL, '{GAME_ID}', '{TRACK_ID}',
                 '{CAR_ID}', 'dry', 'e2e/primary.json', 'e2e-primary',
                 '2026-11-20T10:00:00Z', '2026-11-20T10:00:00Z', 0, 0, NULL, NULL),
                ('{COMPARISON_SETUP_ID}', 'Barcelona Qualifying Setup', NULL, '{GAME_ID}', '{TRACK_ID}',
                 '{CAR_ID}', 'dry', 'e2e/comparison.json', 'e2e-comparison',
                 '2026-11-21T10:00:00Z', '2026-11-21T10:00:00Z', 0, 0, NULL, NULL);

            INSERT INTO setup_values (setup_id, category, key, value, additional_value, unit) VALUES
                ('{PRIMARY_SETUP_ID}', 'Tyres', 'Front pressure', 26.5, NULL, 'psi'),
                ('{PRIMARY_SETUP_ID}', 'Electronics', 'Traction control', 4, NULL, NULL),
                ('{COMPARISON_SETUP_ID}', 'Tyres', 'Front pressure', 27.1, NULL, 'psi'),
                ('{COMPARISON_SETUP_ID}', 'Electronics', 'Traction control', 3, NULL, NULL);

            INSERT INTO sessions (
                id, user_id, game_id, layout_id, car_id, status, length, session_type,
                is_online, started_at, ended_at, conditions, average_temperature,
                analysis_status, analysis_generated_at, reference_lap_id, analysis_metrics,
                analysis_feedback, is_synced, sync_excluded, sync_owner_id, server_is_public,
                last_synced_metadata_hash, needs_setup_link_refresh
            ) VALUES
                ('{PRIMARY_SESSION_ID}', NULL, '{GAME_ID}', '{LAYOUT_ID}', '{CAR_ID}', 'finished',
                 720000, 'practice', 0, '2026-11-21T10:00:00Z', '2026-11-21T10:12:00Z',
                 'dry', 24.0, 'completed', '2026-11-21T10:13:00Z', 'e2e-lap-primary-2',
                 '[{{"metrics_type":"pace consistency","value":82,"raw_value":0.82,"unit":null,"confidence":0.94,"sample_count":2}},{{"metrics_type":"braking consistency","value":76,"raw_value":0.76,"unit":null,"confidence":0.91,"sample_count":2}}]',
                 '[{{"feedback_type":"strength","message":"Throttle application is repeatable across the measured laps.","corner":null,"severity":"info","confidence":0.93,"estimated_time_loss":null,"evidence":"Stable throttle traces","supporting_lap_ids":["e2e-lap-primary-1","e2e-lap-primary-2"],"track_position_start":0.35,"track_position_end":0.55}},{{"feedback_type":"weakness","message":"Brake release varies into the final sector.","corner":10,"severity":"medium","confidence":0.88,"estimated_time_loss":240,"evidence":"Release point spread","supporting_lap_ids":["e2e-lap-primary-1","e2e-lap-primary-2"],"track_position_start":0.72,"track_position_end":0.80}}]',
                 0, 0, NULL, NULL, NULL, 0),
                ('{COMPARISON_SESSION_ID}', NULL, '{GAME_ID}', '{LAYOUT_ID}', '{CAR_ID}', 'finished',
                 680000, 'practice', 0, '2026-11-20T10:00:00Z', '2026-11-20T10:11:20Z',
                 'dry', 23.0, 'completed', '2026-11-20T10:12:00Z', 'e2e-lap-comparison-2',
                 '[{{"metrics_type":"pace consistency","value":74,"raw_value":0.74,"unit":null,"confidence":0.90,"sample_count":2}}]',
                 '[]', 0, 0, NULL, NULL, NULL, 0);

            INSERT INTO laps (
                id, session_id, lap_number, lap_time, sector1_time, sector2_time, sector3_time,
                is_valid, setup_id, track_conditions, weather, air_temperature,
                track_temperature, grip_level, rubber_level, wind_speed, wind_direction
            ) VALUES
                ('e2e-lap-primary-1', '{PRIMARY_SESSION_ID}', 1, 91000, 30000, 30500, 30500, 1,
                 '{PRIMARY_SETUP_ID}', 'dry', 'clear', 24.0, 31.0, 'optimal', 1.0, 2.0, 'n'),
                ('e2e-lap-primary-2', '{PRIMARY_SESSION_ID}', 2, 89500, 29500, 30000, 30000, 1,
                 '{PRIMARY_SETUP_ID}', 'dry', 'clear', 24.0, 31.0, 'optimal', 1.0, 2.0, 'n'),
                ('e2e-lap-comparison-1', '{COMPARISON_SESSION_ID}', 1, 92500, 30500, 31000, 31000, 1,
                 '{COMPARISON_SETUP_ID}', 'dry', 'clear', 23.0, 30.0, 'optimal', 1.0, 1.5, 'ne'),
                ('e2e-lap-comparison-2', '{COMPARISON_SESSION_ID}', 2, 90200, 29800, 30200, 30200, 1,
                 '{COMPARISON_SETUP_ID}', 'dry', 'clear', 23.0, 30.0, 'optimal', 1.0, 1.5, 'ne');

            INSERT INTO training_plans (
                id, user_id, game_id, car_class, focus_metric_id, focus_metric_baseline_score,
                focus_metric_final_score, is_result_seen, name, description, status, created_at,
                last_updated_at, started_at, ended_at
            ) VALUES (
                '{TRAINING_PLAN_ID}', NULL, '{GAME_ID}', 'GT3', 'braking consistency', 68,
                NULL, 0, 'Braking Consistency Builder', 'Build repeatable braking references.',
                'in progress', '2026-11-18T08:00:00Z', '2026-11-21T08:00:00Z',
                '2026-11-18T08:00:00Z', NULL
            );

            INSERT INTO training_weeks (
                id, training_id, week_number, name, description, status, scheduled_start_date,
                scheduled_end_date, last_updated_at, started_at, ended_at
            ) VALUES (
                'e2e-training-week', '{TRAINING_PLAN_ID}', 1, 'Reference Points',
                'Establish repeatable braking markers.', 'in progress', '2026-11-18',
                '2026-11-24', '2026-11-21T08:00:00Z', '2026-11-18T08:00:00Z', NULL
            );

            INSERT INTO workouts (
                id, training_week_id, order_number, name, description, duration, layout_id,
                status, last_updated_at, started_at, ended_at
            ) VALUES
                ('e2e-workout-complete', 'e2e-training-week', 1, 'Marker discovery',
                 'Choose stable braking references.', 20, '{LAYOUT_ID}', 'finished',
                 '2026-11-20T08:00:00Z', '2026-11-20T07:30:00Z', '2026-11-20T08:00:00Z'),
                ('e2e-workout-next', 'e2e-training-week', 2, 'Repeatability run',
                 'Repeat ten laps using the selected markers.', 30, '{LAYOUT_ID}', 'not started',
                 NULL, NULL, NULL);
            "#
        ))
        .map_err(|error| error.to_string())?;

    transaction.commit().map_err(|error| error.to_string())
}

/** Writes a telemetry fixture for a specific session and lap. */
fn write_telemetry_fixture(
    directory: &std::path::Path,
    session_id: &str,
    lap_id: &str,
    timestamp_offset: u64,
) -> Result<(), String> {
    let path = get_lap_telemetry_path_in_directory(directory, session_id, "timed", lap_id)?;
    let template: StoredTelemetrySample =
        serde_json::from_str(include_str!("telemetry/fixtures/acc_stored_sample.jsonl").trim())
            .map_err(|error| error.to_string())?;

    for index in 0..24_u64 {
        let mut sample = template.clone();
        sample.session_id = session_id.into();
        sample.lap_id = lap_id.into();
        sample.lap_type = "timed".into();
        sample.timestamp = 1_800_000_000_000 + timestamp_offset + index * 100;
        sample.session.normalized_track_position = index as f32 / 23.0;
        sample.physics.speed = 120.0 + index as f32 * 2.0;
        sample.physics.throttle = (index as f32 / 23.0).clamp(0.0, 1.0);
        sample.physics.brake = (1.0 - sample.physics.throttle).max(0.0);
        append_telemetry_to_file(&path, &sample)?;
    }

    compress_file(&path).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{run_migrations, run_seeding};

    #[test]
    fn database_fixture_reset_is_idempotent() {
        let mut connection = Connection::open_in_memory().unwrap();
        run_migrations(&connection).unwrap();
        run_seeding(&connection).unwrap();

        reset_database(&mut connection).unwrap();
        reset_database(&mut connection).unwrap();

        let sessions: i64 = connection
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .unwrap();
        let laps: i64 = connection
            .query_row("SELECT COUNT(*) FROM laps", [], |row| row.get(0))
            .unwrap();
        let setups: i64 = connection
            .query_row("SELECT COUNT(*) FROM setups", [], |row| row.get(0))
            .unwrap();
        let plans: i64 = connection
            .query_row("SELECT COUNT(*) FROM training_plans", [], |row| row.get(0))
            .unwrap();

        assert_eq!((sessions, laps, setups, plans), (2, 4, 2, 1));
    }
}
