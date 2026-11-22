use chrono::{DateTime, Duration, Local, Utc};
use rusqlite::Connection;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::query;
use query::{
    cars::get_car_class_by_id,
    games::get_game_by_id,
    sessions::{get_layout_session_counts_by_game_and_car_class, is_session_analysis_completed},
    track_layouts::get_track_layout_by_id,
    tracks::get_track_by_id,
    training::{
        cancel_pending_training_plan_ai_enhancement, complete_training_plan_ai_enhancement,
        complete_workout_and_update_progress, fail_training_plan_ai_enhancement,
        get_aggregated_metric_score, get_next_pending_workout, get_training_plan_ai_context,
        get_training_plan_option_metrics, get_training_plan_status, get_unscored_finished_plan,
        is_active_plan_exists, save_generated_training_plan,
        save_pending_training_plan_ai_enhancement, set_training_plan_ai_runtime_request,
        set_training_plan_cancelled, set_training_plan_final_score, set_training_plan_result_seen,
        TrainingPlanAiCompletion,
    },
};

use crate::structs;
use structs::{
    AiErrorDetails, AppState, CoachingStyle, GeneratedTrainingPlan, LayoutCategory, Session,
    TrainingIntensity, TrainingPlan, TrainingPlanAiOutput, TrainingPlanAiStatus,
    TrainingPlanAiStatusEvent, TrainingPlanOption, TrainingWeek, Workout,
};

use crate::local_ai::prompts::{
    build_training_plan_request_v1, parse_training_plan_output_v1, TrainingFocusMetricV1,
    TrainingPlanDraftV1, TrainingPlanPromptInputV1, TrainingWeekDraftV1, TrainingWorkoutDraftV1,
    TRAINING_PLAN_PROMPT_VERSION,
};
use crate::local_ai::{AiEngineError, AiReasoningMode, LocalAiState};
use crate::local_model::{default_model_provenance, ModelProvenance};

use crate::telemetry;
use telemetry::get_session_telemetry_time_range;

type CarClasses = HashMap<String, Vec<String>>;
type LayoutCategories = HashMap<String, Vec<LayoutCategory>>;

/** Required number of laps for a training session. */
const REQUIRED_LAP_COUNT: usize = 2;
/** Event name for training plan AI status changes. */
const TRAINING_PLAN_AI_STATUS_EVENT: &str = "training_plan_ai_status_changed";
/** Threshold for considering an improvement in the trend of the focus metric. */
const TREND_IMPROVEMENT_THRESHOLD: f64 = 3.0;

#[derive(Debug)]
pub(crate) struct TrainingPlanAiJob {
    pub(crate) training_plan_id: String,
    pub(crate) generation_id: String,
    pub(crate) prompt_input: TrainingPlanPromptInputV1,
    pub(crate) model_provenance: ModelProvenance,
}

/** Spawns an asynchronous task to enhance a training plan using the local AI engine. */
pub(crate) fn spawn_training_plan_ai_enhancement(app_handle: AppHandle, job: TrainingPlanAiJob) {
    emit_training_plan_ai_status(
        &app_handle,
        &job.training_plan_id,
        TrainingPlanAiStatus::Pending,
    );

    let db_connection = app_handle.state::<AppState>().db_connection.clone();

    tauri::async_runtime::spawn(async move {
        let ai_state = app_handle.state::<LocalAiState>();
        let notify = |training_plan_id: &str, status: TrainingPlanAiStatus| {
            emit_training_plan_ai_status(&app_handle, training_plan_id, status);
        };

        if let Err(error) = run_training_plan_ai_enhancement_with_dependencies(
            &db_connection,
            ai_state.inner(),
            job,
            &notify,
        )
        .await
        {
            tracing::error!(
                error = %error,
                "Training plan AI enhancement failed to update state"
            );
        }
    });
}

/**
 * Runs the training plan AI enhancement process with the provided dependencies.
 *
 * # Parameters
 * - `db_connection`: A reference to the database connection.
 * - `ai_state`: The local AI state used to submit and manage AI requests.
 * - `job`: The training plan AI job containing the plan ID, generation ID and prompt input.
 * - `notify`: A callback function to notify about AI status changes.
 *
 * # Returns
 * `Ok(())` if the process completed successfully, or an error if it fails.
 */
pub(crate) async fn run_training_plan_ai_enhancement_with_dependencies<F>(
    db_connection: &Arc<Mutex<Connection>>,
    ai_state: &LocalAiState,
    job: TrainingPlanAiJob,
    notify: &F,
) -> Result<(), String>
where
    F: Fn(&str, TrainingPlanAiStatus),
{
    let request = match build_training_plan_request_v1(&job.prompt_input) {
        Ok(request) => request.bind(job.model_provenance.clone(), None),
        Err(error) => {
            persist_training_plan_ai_failure(
                db_connection,
                &job,
                ai_error_details(&error),
                TrainingPlanAiStatus::Failed,
                None,
                notify,
            )?;
            return Ok(());
        }
    };

    let started = Instant::now();
    let request_handle = ai_state.submit(request);
    let request_handle = match request_handle {
        Ok(handle) => handle,
        Err(error) => {
            let status = if error.code == "model_not_installed" {
                TrainingPlanAiStatus::NotAvailable
            } else {
                TrainingPlanAiStatus::Failed
            };
            persist_training_plan_ai_failure(
                db_connection,
                &job,
                ai_error_details(&error),
                status,
                Some(elapsed_millis(started)),
                notify,
            )?;
            return Ok(());
        }
    };

    let runtime_request_id = request_handle.request_id.clone();
    let request_is_current = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        set_training_plan_ai_runtime_request(
            &conn,
            &job.training_plan_id,
            &job.generation_id,
            &runtime_request_id,
            &request_handle.model_provenance,
        )?
    };

    // if the request is no longer the current one, cancel it
    if !request_is_current {
        let _ = ai_state.cancel_request(&runtime_request_id);
        return Ok(());
    }

    // no database lock is held while the runtime loads or generates
    let generation_result = match request_handle.result().await {
        Ok(result) => result,
        Err(error) => {
            persist_training_plan_ai_failure(
                db_connection,
                &job,
                ai_error_details(&error),
                TrainingPlanAiStatus::Failed,
                Some(elapsed_millis(started)),
                notify,
            )?;
            return Ok(());
        }
    };

    let output = match parse_training_plan_output_v1(&generation_result.text)
        .map_err(|e| ai_error_details(&e))
        .and_then(|output| {
            validate_training_plan_ai_output(output, &job.prompt_input.deterministic_draft)
        }) {
        Ok(output) => output,
        Err(error) => {
            persist_training_plan_ai_failure(
                db_connection,
                &job,
                error,
                TrainingPlanAiStatus::Failed,
                Some(elapsed_millis(started)),
                notify,
            )?;
            return Ok(());
        }
    };

    let completed_at = Utc::now().to_rfc3339();
    let completed = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        complete_training_plan_ai_enhancement(
            &conn,
            &job.training_plan_id,
            &job.generation_id,
            TrainingPlanAiCompletion {
                output: &output,
                model: &generation_result.model_provenance,
                prompt_version: &generation_result.prompt_version,
                reasoning_mode: generation_result.reasoning_mode.as_str(),
                sampling_seed: generation_result.sampling_seed,
                completed_at: &completed_at,
                latency_ms: elapsed_millis(started),
                load_duration_ms: generation_result.load_duration_ms,
                generation_duration_ms: generation_result.generation_duration_ms,
                prompt_tokens: generation_result.prompt_tokens,
                completion_tokens: generation_result.completion_tokens,
            },
        )?
    };

    if completed {
        tracing::info!(
            training_plan_id = %job.training_plan_id,
            latency_ms = elapsed_millis(started),
            load_duration_ms = generation_result.load_duration_ms,
            generation_duration_ms = generation_result.generation_duration_ms,
            prompt_tokens = generation_result.prompt_tokens,
            completion_tokens = generation_result.completion_tokens,
            "Training plan AI enhancement completed"
        );
        notify(&job.training_plan_id, TrainingPlanAiStatus::Completed);
    }

    Ok(())
}

/** Persists a training plan AI failure in the database and notifies the frontend. */
fn persist_training_plan_ai_failure<F>(
    db_connection: &Arc<Mutex<Connection>>,
    job: &TrainingPlanAiJob,
    error: AiErrorDetails,
    status: TrainingPlanAiStatus,
    latency_ms: Option<u64>,
    notify: &F,
) -> Result<(), String>
where
    F: Fn(&str, TrainingPlanAiStatus),
{
    let completed_at = Utc::now().to_rfc3339();
    let updated = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        fail_training_plan_ai_enhancement(
            &conn,
            &job.training_plan_id,
            &job.generation_id,
            status.clone(),
            &error,
            &completed_at,
            latency_ms,
        )?
    };

    if updated {
        notify(&job.training_plan_id, status);
    }

    Ok(())
}

/** Emits a training plan AI status event to the frontend. */
pub(crate) fn emit_training_plan_ai_status(
    app_handle: &AppHandle,
    training_plan_id: &str,
    status: TrainingPlanAiStatus,
) {
    let _ = app_handle.emit(
        TRAINING_PLAN_AI_STATUS_EVENT,
        TrainingPlanAiStatusEvent {
            training_plan_id: training_plan_id.to_string(),
            status,
        },
    );
}

/** Returns the elapsed time in milliseconds since the given `Instant`. */
fn elapsed_millis(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/** Converts an `AiEngineError` into `AiErrorDetails`. */
fn ai_error_details(error: &AiEngineError) -> AiErrorDetails {
    AiErrorDetails {
        code: error.code.clone(),
        message: error.message.clone(),
        retryable: error.retryable,
    }
}

// spawns an asynchronous task to check the progress of a workout
pub(crate) fn spawn_workout_progress_check(
    app_handle: AppHandle,
    db_connection: Arc<Mutex<Connection>>,
    session: Session,
) {
    tauri::async_runtime::spawn(async move {
        let result = tauri::async_runtime::spawn_blocking(move || {
            check_workout_progress(&app_handle, &db_connection, &session)
        })
        .await;

        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(
                error = %error,
                "Workout progress check failed"
            ),
            Err(error) => tracing::warn!(
                error = %error,
                "Workout progress task failed"
            ),
        }
    });
}

// checks the progress of a workout with the given session and updates the training plan accordingly
fn check_workout_progress(
    app_handle: &AppHandle,
    db_connection: &Arc<Mutex<Connection>>,
    session: &Session,
) -> Result<(), String> {
    check_workout_progress_with_time_range(
        db_connection,
        session,
        |session_id| get_session_telemetry_time_range(app_handle, session_id),
        || Ok(()),
    )
}

fn check_workout_progress_with_time_range(
    db_connection: &Arc<Mutex<Connection>>,
    session: &Session,
    telemetry_time_range: impl FnOnce(&str) -> Result<Option<(u64, u64)>, String>,
    before_workout_recheck: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    // if the session does not have the required number of laps, skip the workout progress check
    if session.laps.len() < REQUIRED_LAP_COUNT {
        return Ok(());
    }

    // get the session end date in a "YYYY-MM-DD" format
    let session_end_date = DateTime::parse_from_rfc3339(&session.ended_at)
        .map_err(|e| format!("Invalid session end time: {e}"))?
        .with_timezone(&Local)
        .date_naive()
        .to_string();

    let pending_workout = {
        let conn = db_connection
            .lock()
            .map_err(|_| "Database lock was poisoned".to_string())?;
        get_next_pending_workout(&conn, &session.game_id, &session.car_id, &session_end_date)?
    };

    // if there is no pending workout, skip the workout progress check
    let Some(pending_workout) = pending_workout else {
        return Ok(());
    };

    // if the workout layout does not match the session layout, skip the workout progress check
    if !workout_layout_matches(&session.layout_id, pending_workout.layout_id.as_deref()) {
        return Ok(());
    }

    // get the time range of the session telemetry
    let Some((first_timestamp, last_timestamp)) = telemetry_time_range(&session.id)? else {
        return Ok(());
    };

    // if the session duration does not exceed the required workout duration, skip the workout progress check
    if !exceeds_required_workout_duration(
        first_timestamp,
        last_timestamp,
        pending_workout.duration,
    )? {
        return Ok(());
    }

    let workout_started_at = telemetry_timestamp_to_rfc3339(first_timestamp)?;
    let current_time = Utc::now().to_rfc3339();
    before_workout_recheck()?;

    let mut conn = db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    let transaction = conn.transaction().map_err(|e| e.to_string())?;

    // get the current pending workout again to ensure it hasn't changed since we started
    let current_workout = get_next_pending_workout(
        &transaction,
        &session.game_id,
        &session.car_id,
        &session_end_date,
    )?;

    // if the workout has changed since we started, skip the workout progress check
    if current_workout.as_ref() != Some(&pending_workout) {
        return Ok(());
    }

    // complete the workout and update the progress
    let plan_finished = complete_workout_and_update_progress(
        &transaction,
        &pending_workout,
        &workout_started_at,
        &current_time,
    )?;

    // if the training plan is finished and the session analysis is completed, set the final score
    if plan_finished && is_session_analysis_completed(&transaction, &session.id)? {
        if let Some(score) = get_aggregated_metric_score(
            &transaction,
            &session.game_id,
            &pending_workout.car_class,
            &pending_workout.focus_metric_id,
        )? {
            set_training_plan_final_score(
                &transaction,
                &pending_workout.training_plan_id,
                score,
                &current_time,
            )?;
        }
    }

    // commit the transaction to persist the changes
    transaction.commit().map_err(|e| e.to_string())?;

    tracing::info!(
        training_plan_id = %pending_workout.training_plan_id,
        workout_id = %pending_workout.workout_id,
        plan_finished,
        "Training workout completed"
    );

    Ok(())
}

// returns true if the workout layout is either not specified or matches the session layout
fn workout_layout_matches(session_layout_id: &str, workout_layout_id: Option<&str>) -> bool {
    workout_layout_id.is_none_or(|layout_id| layout_id == session_layout_id)
}

// returns true if the session duration exceeds the required workout duration
fn exceeds_required_workout_duration(
    first_timestamp: u64,
    last_timestamp: u64,
    workout_duration_minutes: i32,
) -> Result<bool, String> {
    // convert the workout duration from minutes to milliseconds
    let required_duration = u64::try_from(workout_duration_minutes)
        .map_err(|_| "Workout duration cannot be negative".to_string())?
        .checked_mul(60_000)
        .ok_or_else(|| "Workout duration is too large".to_string())?;

    let session_duration = last_timestamp
        .checked_sub(first_timestamp)
        .ok_or_else(|| "Session telemetry timestamps are invalid".to_string())?;

    Ok(session_duration >= required_duration)
}

// converts and returns a telemetry timestamp as an RFC 3339 formatted string
fn telemetry_timestamp_to_rfc3339(timestamp: u64) -> Result<String, String> {
    let timestamp =
        i64::try_from(timestamp).map_err(|_| "Telemetry timestamp is out of range".to_string())?;

    DateTime::<Utc>::from_timestamp_millis(timestamp)
        .ok_or_else(|| "Telemetry timestamp is invalid".to_string())
        .map(|value| value.to_rfc3339())
}

// resolves and sets the final score for a finished training plan associated with the given session
pub(crate) fn resolve_finished_training_plan_score(
    db_connection: &Arc<Mutex<Connection>>,
    session: &Session,
) -> Result<(), String> {
    let mut conn = db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    let transaction = conn.transaction().map_err(|e| e.to_string())?;

    let car_class = get_car_class_by_id(&transaction, &session.car_id)?;

    // get the unscored finished training plan's ID and focus metric ID for the current session
    let Some((training_plan_id, focus_metric_id)) = get_unscored_finished_plan(
        &transaction,
        &session.game_id,
        &car_class,
        &session.ended_at,
    )?
    else {
        // if there is no unscored finished plan, simply commit the transaction
        transaction.commit().map_err(|e| e.to_string())?;
        return Ok(());
    };

    // get the aggregated metric score for the focus metric of the current session
    let Some(score) =
        get_aggregated_metric_score(&transaction, &session.game_id, &car_class, &focus_metric_id)?
    else {
        // if there is no aggregated metric score for the focus metric, simply commit the transaction
        transaction.commit().map_err(|e| e.to_string())?;
        return Ok(());
    };

    // set the final score for the training plan
    set_training_plan_final_score(
        &transaction,
        &training_plan_id,
        score,
        &Utc::now().to_rfc3339(),
    )?;

    // on success commit the transaction to persist the final score
    transaction.commit().map_err(|e| e.to_string())
}

// loads the car classes from the embedded JSON file located at "src-tauri/src/car-classes.json"
fn load_car_classes() -> Result<CarClasses, String> {
    serde_json::from_str(include_str!("car-classes.json"))
        .map_err(|error| format!("Invalid car class configuration: {error}"))
}

// loads the layout categories from the embedded JSON file located at "src-tauri/src/layout-categories.json"
fn load_layout_categories() -> Result<LayoutCategories, String> {
    serde_json::from_str(include_str!("layout-categories.json"))
        .map_err(|error| format!("Invalid layout category configuration: {error}"))
}

// validates that the given car class is supported for the given game
pub(crate) fn validate_car_class(
    conn: &Connection,
    game_id: &String,
    car_class: &str,
) -> Result<(), String> {
    let game_abbreviation = get_game_by_id(conn, game_id)?.abbreviation;

    let car_classes = load_car_classes()?;
    let supported_classes = car_classes
        .get(&game_abbreviation)
        .ok_or_else(|| format!("No car classes are configured for game '{game_abbreviation}'"))?;

    // check if the given car class is in the list of supported classes for the game
    if !supported_classes.iter().any(|value| value == car_class) {
        return Err(format!(
            "Car class '{car_class}' is not supported for game '{game_abbreviation}'"
        ));
    }

    Ok(())
}

pub fn get_training_plan_options(
    state: &AppState,
    game_id: String,
    car_class: String,
) -> Result<Vec<TrainingPlanOption>, String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    let option_metrics = get_training_plan_option_metrics(&conn, &game_id, &car_class)?;

    Ok(option_metrics
        .into_iter()
        .map(|metric| create_training_plan_option(&metric.name))
        .collect())
}

// allow dead code for normal builds, because this function is only used for testing
#[cfg_attr(not(test), allow(dead_code))]
pub fn generate_training_plan(
    state: &AppState,
    game_id: String,
    car_class: String,
    focus_metric_id: String,
    coaching_style: CoachingStyle,
    training_plan_intensity: TrainingIntensity,
) -> Result<GeneratedTrainingPlan, String> {
    generate_training_plan_with_ai_job(
        state,
        game_id,
        car_class,
        focus_metric_id,
        coaching_style,
        training_plan_intensity,
        default_model_provenance(),
    )
    .map(|(generated, _)| generated)
}

/** Creates a training plan along with its associated AI job. */
pub(crate) fn generate_training_plan_with_ai_job(
    state: &AppState,
    game_id: String,
    car_class: String,
    focus_metric_id: String,
    coaching_style: CoachingStyle,
    training_plan_intensity: TrainingIntensity,
    model_provenance: ModelProvenance,
) -> Result<(GeneratedTrainingPlan, TrainingPlanAiJob), String> {
    if training_plan_intensity == TrainingIntensity::Dev && !cfg!(debug_assertions) {
        return Err("The dev training intensity is only available in debug builds".to_string());
    }

    let mut conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    generate_and_save_training_plan(
        &mut conn,
        &game_id,
        &car_class,
        &focus_metric_id,
        coaching_style,
        training_plan_intensity,
        model_provenance,
    )
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn cancel_training_plan(state: &AppState, training_plan_id: String) -> Result<(), String> {
    cancel_training_plan_internal(state, &training_plan_id).map(|_| ())
}

/** Cancels a training plan and its associated AI enhancement if present. */
pub(crate) fn cancel_training_plan_with_ai(
    state: &AppState,
    ai_state: &LocalAiState,
    training_plan_id: String,
) -> Result<bool, String> {
    let (runtime_request_id, enhancement_cancelled) =
        cancel_training_plan_internal(state, &training_plan_id)?;

    if let Some(request_id) = runtime_request_id {
        // a request may have completed between the database update and this call,
        // the generation/status guard still prevents its result from being saved
        let _ = ai_state.cancel_request(&request_id);
    }

    Ok(enhancement_cancelled)
}

/**
 * Cancels a training plan by the given training plan ID.
 *
 * # Returns
 * A tuple containing the runtime request ID (if any) and a boolean indicating whether the
 * associated AI enhancement was cancelled or not, or an error if the cancellation failed.
*/
fn cancel_training_plan_internal(
    state: &AppState,
    training_plan_id: &str,
) -> Result<(Option<String>, bool), String> {
    let mut conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    let transaction = conn.transaction().map_err(|error| error.to_string())?;

    // check the current status of the training plan to ensure it can be cancelled
    // if the status is "cancelled" or "finished", return an error indicating that the plan cannot be cancelled
    let status = get_training_plan_status(&transaction, training_plan_id)?;
    match status.as_str() {
        "not started" | "in progress" => {}
        "cancelled" => {
            return Err(format!(
                "Training plan '{training_plan_id}' is already cancelled"
            ));
        }
        "finished" => {
            return Err(format!(
                "Training plan '{training_plan_id}' is already finished"
            ));
        }
        _ => {
            return Err(format!(
                "Training plan '{training_plan_id}' cannot be cancelled from status '{status}'"
            ));
        }
    }

    // update the training plan status to "cancelled" and set the last updated timestamp to the current time
    // inside the transaction
    let current_time = Utc::now().to_rfc3339();
    set_training_plan_cancelled(&transaction, training_plan_id, &current_time)?;
    let enhancement_was_pending = transaction
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM training_plan_ai_enhancements
                WHERE training_plan_id = ?1 AND status = 'pending'
             )",
            [training_plan_id],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|e| e.to_string())?;
    let runtime_request_id =
        cancel_pending_training_plan_ai_enhancement(&transaction, training_plan_id, &current_time)?;

    // commit the transaction on success to persist the changes to the database
    transaction.commit().map_err(|e| e.to_string())?;

    tracing::info!(training_plan_id, "Training plan cancelled");

    Ok((runtime_request_id, enhancement_was_pending))
}

pub fn mark_training_plan_result_seen(
    state: &AppState,
    training_plan_id: String,
) -> Result<(), String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    // check the current status of the training plan to ensure it can be marked as seen
    let status = get_training_plan_status(&conn, &training_plan_id)?;

    if status != "finished" {
        return Err(format!(
            "Training plan '{training_plan_id}' is not finished"
        ));
    }

    set_training_plan_result_seen(&conn, &training_plan_id, &Utc::now().to_rfc3339())
}

/**
 * Generates a new training plan and saves it to the database.
 *
 * # Returns
 * A tuple containing the generated training plan, weeks and workouts and the associated AI job.
*/
fn generate_and_save_training_plan(
    conn: &mut Connection,
    game_id: &String,
    car_class: &str,
    focus_metric_id: &str,
    coaching_style: CoachingStyle,
    training_plan_intensity: TrainingIntensity,
    model_provenance: ModelProvenance,
) -> Result<(GeneratedTrainingPlan, TrainingPlanAiJob), String> {
    // start a database transaction to ensure that all inserts are atomic and can be rolled back in case of an error
    let transaction = conn.transaction().map_err(|error| error.to_string())?;

    validate_car_class(&transaction, game_id, car_class)?;

    if is_active_plan_exists(&transaction, game_id, car_class)? {
        return Err(format!(
            "A training plan already exists for game '{game_id}' and car class '{car_class}'"
        ));
    }

    let option_metrics = get_training_plan_option_metrics(&transaction, game_id, car_class)?;
    let focus_metric = option_metrics
        .into_iter()
        .find(|metric| get_metric_id(&metric.name) == focus_metric_id)
        .ok_or_else(|| {
            format!("Metric '{focus_metric_id}' is currently not available for training")
        })?;

    let week_stages = if training_plan_intensity == TrainingIntensity::Dev {
        vec!["Development Test"]
    } else {
        get_week_stages(focus_metric.score)
    };
    let durations = get_workout_durations(training_plan_intensity, week_stages.len());
    let layout_id = select_training_layout(&transaction, game_id, car_class, focus_metric_id)?;
    let layout_name = layout_id
        .as_deref()
        .map(|id| get_track_layout_by_id(&transaction, id))
        .transpose()?
        .map(|layout| get_track_by_id(&transaction, &layout.track_id))
        .transpose()?
        .map(|track| track.name);

    let current_time = Utc::now().to_rfc3339();
    let metric_title = display_metric_name(&focus_metric.name);
    let objective = get_technical_objective(focus_metric_id);
    let plan_title = get_plan_title(&metric_title, coaching_style);
    let plan_description =
        get_plan_description(&metric_title, week_stages.len(), &durations, coaching_style);
    let plan_id = Uuid::new_v4().to_string();

    // create the training plan object with the generated values
    let training_plan = TrainingPlan {
        id: plan_id.clone(),
        user_id: None,
        game_id: game_id.clone(),
        car_class: car_class.to_string(),
        focus_metric_id: focus_metric_id.to_string(),
        focus_metric_baseline_score: Some(focus_metric.score),
        focus_metric_final_score: None,
        is_result_seen: false,
        name: plan_title,
        description: Some(plan_description),
        status: "not started".to_string(),
        created_at: current_time.clone(),
        last_updated_at: Some(current_time.clone()),
        started_at: None,
        ended_at: None,
    };

    let (weeks, workouts) = generate_training_weeks(
        &plan_id,
        &week_stages,
        &durations,
        &layout_id,
        &layout_name,
        &current_time,
        &metric_title,
        objective,
        coaching_style,
    );

    let ai_context =
        get_training_plan_ai_context(&transaction, game_id, car_class, focus_metric_id)?;
    let generation_id = Uuid::new_v4().to_string();
    let prompt_input = build_training_plan_prompt_input(
        &training_plan,
        &weeks,
        &workouts,
        focus_metric.score,
        focus_metric.confidence,
        calculate_focus_metric_trend(&ai_context.focus_metric_samples),
        ai_context.strengths,
        ai_context.weaknesses,
        layout_name,
        coaching_style,
        training_plan_intensity,
    );

    // save the generated training plan, weeks and workouts to the database inside the transaction
    save_generated_training_plan(&transaction, &training_plan, &weeks, &workouts)?;

    // save the AI enhancement metadata for the training plan
    save_pending_training_plan_ai_enhancement(
        &transaction,
        &plan_id,
        &generation_id,
        &model_provenance,
        TRAINING_PLAN_PROMPT_VERSION,
        AiReasoningMode::NonThinking.as_str(),
        None,
        &current_time,
    )?;

    // commit the transaction on success to persist the changes to the database
    transaction.commit().map_err(|error| error.to_string())?;

    tracing::info!(
        training_plan_id = %plan_id,
        game_id = %game_id,
        car_class,
        focus_metric_id,
        week_count = weeks.len(),
        workout_count = workouts.len(),
        "Training plan generated"
    );

    // return the generated training plan, weeks and workouts for immediate use in the frontend
    let generated_plan = GeneratedTrainingPlan {
        training_plan,
        weeks,
        workouts,
    };
    Ok((
        generated_plan,
        TrainingPlanAiJob {
            training_plan_id: plan_id,
            generation_id,
            prompt_input,
            model_provenance,
        },
    ))
}

/**
 * Constructs the prompt input required for generating a training plan based on the provided parameters.
 */
#[allow(clippy::too_many_arguments)]
fn build_training_plan_prompt_input(
    training_plan: &TrainingPlan,
    weeks: &[TrainingWeek],
    workouts: &[Workout],
    focus_metric_score: i32,
    focus_metric_confidence: f32,
    trend: Option<String>,
    recent_strengths: Vec<String>,
    recent_weaknesses: Vec<String>,
    track_name: Option<String>,
    coaching_style: CoachingStyle,
    intensity: TrainingIntensity,
) -> TrainingPlanPromptInputV1 {
    let draft_weeks = weeks
        .iter()
        .map(|week| TrainingWeekDraftV1 {
            week_id: week.id.clone(),
            week_number: week.week_number,
            current_name: week.name.clone(),
            current_description: week.description.clone(),
            scheduled_start_date: week.scheduled_start_date.clone(),
            scheduled_end_date: week.scheduled_end_date.clone(),
            workouts: workouts
                .iter()
                .filter(|workout| workout.training_week_id == week.id)
                .map(|workout| TrainingWorkoutDraftV1 {
                    workout_id: workout.id.clone(),
                    order_number: workout.order_number,
                    current_name: workout.name.clone(),
                    current_description: workout.description.clone(),
                    duration_minutes: workout.duration,
                    layout_id: workout.layout_id.clone(),
                })
                .collect(),
        })
        .collect();

    TrainingPlanPromptInputV1 {
        focus_metric: TrainingFocusMetricV1 {
            metric_id: training_plan.focus_metric_id.clone(),
            score: focus_metric_score,
            confidence: focus_metric_confidence,
            trend,
        },
        recent_strengths,
        recent_weaknesses,
        game_id: training_plan.game_id.clone(),
        track_name,
        car_class: training_plan.car_class.clone(),
        coaching_style: coaching_style_name(coaching_style).to_string(),
        intensity: training_intensity_name(intensity).to_string(),
        deterministic_draft: TrainingPlanDraftV1 {
            plan_id: training_plan.id.clone(),
            current_name: training_plan.name.clone(),
            current_description: training_plan.description.clone(),
            weeks: draft_weeks,
        },
    }
}

/** Returns the name of the coaching style as a static string. */
fn coaching_style_name(style: CoachingStyle) -> &'static str {
    match style {
        CoachingStyle::Motivational => "motivational",
        CoachingStyle::Balanced => "balanced",
        CoachingStyle::Analytical => "analytical",
    }
}

/** Returns the name of the training intensity as a static string. */
fn training_intensity_name(intensity: TrainingIntensity) -> &'static str {
    match intensity {
        TrainingIntensity::Light => "light",
        TrainingIntensity::Medium => "medium",
        TrainingIntensity::Intense => "intense",
        TrainingIntensity::Dev => "dev",
    }
}

/** Calculates the current trend of the focus metric based on recent samples.
 *
 * # Returns
 * A string representing the trend: `improving`, `declining`, or `stable`, or
 * `None` if there are not enough samples to calculate a meaningful trend.
 */
fn calculate_focus_metric_trend(samples: &[structs::AnalysisMetrics]) -> Option<String> {
    // at least 4 samples are required to calculate a meaningful trend
    if samples.len() < 4 {
        return None;
    }

    let midpoint = samples.len().div_ceil(2);
    let newer = confidence_weighted_metric_average(&samples[..midpoint])?;
    let older = confidence_weighted_metric_average(&samples[midpoint..])?;
    let difference = newer - older;

    Some(
        if difference >= TREND_IMPROVEMENT_THRESHOLD {
            "improving"
        } else if difference <= -TREND_IMPROVEMENT_THRESHOLD {
            "declining"
        } else {
            "stable"
        }
        .to_string(),
    )
}

/**
 * Calculates the confidence-weighted average of the focus metric from the given samples.
 *
 * # Returns
 * The weighted average (weighted sum divided by confidence sum), or `None` if there are no valid samples.
 */
fn confidence_weighted_metric_average(samples: &[structs::AnalysisMetrics]) -> Option<f64> {
    let (weighted_sum, confidence_sum) = samples
        .iter()
        .filter(|metric| metric.confidence.is_finite())
        .fold((0.0, 0.0), |(weighted_sum, confidence_sum), metric| {
            let confidence = f64::from(metric.confidence.clamp(0.0, 1.0));
            (
                weighted_sum + f64::from(metric.value) * confidence,
                confidence_sum + confidence,
            )
        });

    (confidence_sum > 0.0).then_some(weighted_sum / confidence_sum)
}

/**
 * Validates the AI-generated training plan output against the draft.
 *
 * # Returns
 * The provided `output` parameter if it passes all checks, or an `AiErrorDetails` if validation fails.
 */
fn validate_training_plan_ai_output(
    mut output: TrainingPlanAiOutput,
    draft: &TrainingPlanDraftV1,
) -> Result<TrainingPlanAiOutput, AiErrorDetails> {
    trim_and_validate_text(&mut output.plan_name, 1, 120, "plan name")?;
    trim_and_validate_text(&mut output.plan_description, 1, 2000, "plan description")?;

    if output.weeks.len() != draft.weeks.len() {
        return Err(training_plan_validation_error(
            "The AI response changed the number of training weeks.",
        ));
    }

    let mut week_ids = HashSet::new();
    let mut workout_ids = HashSet::new();
    for (week, draft_week) in output.weeks.iter_mut().zip(&draft.weeks) {
        if week.week_id != draft_week.week_id || !week_ids.insert(week.week_id.clone()) {
            return Err(training_plan_validation_error(
                "The AI response changed, reordered, or duplicated a training week ID.",
            ));
        }

        trim_and_validate_text(&mut week.description, 1, 1000, "week description")?;
        trim_and_validate_text(&mut week.objective, 1, 1000, "week objective")?;

        if week.workouts.len() != draft_week.workouts.len() {
            return Err(training_plan_validation_error(
                "The AI response changed the number of workouts in a training week.",
            ));
        }

        for (workout, draft_workout) in week.workouts.iter_mut().zip(&draft_week.workouts) {
            if workout.workout_id != draft_workout.workout_id
                || !workout_ids.insert(workout.workout_id.clone())
            {
                return Err(training_plan_validation_error(
                    "The AI response changed, reordered, duplicated, or moved a workout ID.",
                ));
            }

            trim_and_validate_text(&mut workout.instructions, 1, 2000, "workout instructions")?;
            trim_and_validate_text(
                &mut workout.success_criteria,
                1,
                500,
                "workout success criteria",
            )?;
        }
    }

    Ok(output)
}

/** Trims the given text value and validates its length to be within the specified range. */
fn trim_and_validate_text(
    value: &mut String,
    minimum: usize,
    maximum: usize,
    field_name: &str,
) -> Result<(), AiErrorDetails> {
    *value = value.trim().to_string();
    let length = value.chars().count();
    if length < minimum || length > maximum {
        return Err(training_plan_validation_error(&format!(
            "The AI {field_name} must be between {minimum} and {maximum} characters long."
        )));
    }

    Ok(())
}

/** Creates an `AiErrorDetails` instance representing a training plan validation error with the given message. */
fn training_plan_validation_error(message: &str) -> AiErrorDetails {
    AiErrorDetails {
        code: "validation_failed".to_string(),
        message: message.to_string(),
        retryable: true,
    }
}

// generates the training weeks and workouts for the given training plan
fn generate_training_weeks(
    plan_id: &str,
    week_stages: &[&str],
    durations: &[i32],
    layout_id: &Option<String>,
    layout_name: &Option<String>,
    current_time: &str,
    metric_title: &str,
    objective: &str,
    coaching_style: CoachingStyle,
) -> (Vec<TrainingWeek>, Vec<Workout>) {
    // use with_capacity to preallocate the vectors for weeks and workouts based on the number of week stages and durations
    // this avoids unnecessary reallocations and improves performance when generating the training plan
    let mut weeks = Vec::with_capacity(week_stages.len());
    let mut workouts = Vec::with_capacity(week_stages.len() * durations.len());
    let current_date = Local::now().date_naive();

    for (week_index, stage) in week_stages.iter().enumerate() {
        let week_id = Uuid::new_v4().to_string();
        let week_number = week_index as i32 + 1;
        let is_final_week = week_index + 1 == week_stages.len();
        let week_title = get_week_title(week_number, stage, coaching_style);
        let week_description = get_week_description(stage, objective, coaching_style);
        let scheduled_start_date = current_date + Duration::weeks(week_index as i64);
        let scheduled_end_date = scheduled_start_date + Duration::days(6);

        weeks.push(TrainingWeek {
            id: week_id.clone(),
            training_id: plan_id.to_string(),
            week_number,
            name: week_title,
            description: Some(week_description),
            status: "not started".to_string(),
            scheduled_start_date: scheduled_start_date.to_string(),
            scheduled_end_date: scheduled_end_date.to_string(),
            last_updated_at: Some(current_time.to_string()),
            started_at: None,
            ended_at: None,
        });

        for (workout_index, duration) in durations.iter().enumerate() {
            let role = get_workout_role(workout_index, durations.len(), is_final_week);
            let workout_id = Uuid::new_v4().to_string();
            let workout_number = workout_index as i32 + 1;
            let workout_title = get_workout_title(metric_title, role, coaching_style);
            let workout_description =
                get_workout_description(role, layout_name, *duration, coaching_style);

            workouts.push(Workout {
                id: workout_id,
                training_week_id: week_id.clone(),
                order_number: workout_number,
                name: workout_title,
                description: Some(workout_description),
                duration: *duration,
                layout_id: layout_id.clone(),
                status: "not started".to_string(),
                last_updated_at: Some(current_time.to_string()),
                started_at: None,
                ended_at: None,
            });
        }
    }

    (weeks, workouts)
}

// determines the stages of a training plan based on the given metric score
// a score <= 40 results in 4 stages, a score between 41 and 60 results in 3 stages,
// a score between 61 and 79 results in 2 stages, and a score >= 80 results in 1 stage
fn get_week_stages(score: i32) -> Vec<&'static str> {
    match score {
        ..=40 => vec![
            "Fundamentals",
            "Consistency",
            "Pace Improvement",
            "Evaluation",
        ],
        41..=60 => vec!["Fundamentals", "Consistency", "Evaluation"],
        61..=79 => vec!["Focused Practice", "Evaluation"],
        _ => vec!["Maintenance"],
    }
}

// determines the workout durations based on the given training intensity and number of weeks
// light intensity trainings have shorter workouts, while medium and intense trainings have longer workouts
// light intensity trainings also have only 2 workouts per week after the first week,
// except if the plan has only 1 week, in which case it has 3 workouts to guarantee a minimum of 3 workouts per plan
fn get_workout_durations(intensity: TrainingIntensity, week_count: usize) -> Vec<i32> {
    match (intensity, week_count) {
        (TrainingIntensity::Light, 1) => vec![15, 20, 25],
        (TrainingIntensity::Light, _) => vec![20, 25],
        (TrainingIntensity::Medium, _) => vec![30, 35, 40],
        (TrainingIntensity::Intense, _) => vec![45, 50, 60],
        (TrainingIntensity::Dev, _) => vec![5, 5, 5],
    }
}

// determines the role of a workout based on its index, the total number of workouts in the week
// and whether it is the final week of the plan
fn get_workout_role(index: usize, _workout_count: usize, is_final_week: bool) -> &'static str {
    match index {
        0 => "Technique Drill",
        1 if is_final_week => "Validation Run",
        1 => "Consistency Run",
        _ => "Validation Run",
    }
}

// determines a technical objective for the given focus metric
fn get_technical_objective(focus_metric_id: &str) -> &'static str {
    match focus_metric_id {
        "steering_smoothness" => {
            "Use one smooth turn-in input and minimise mid-corner corrections."
        }
        "throttle_smoothness" => {
            "Apply throttle progressively and avoid unnecessary lifts after acceleration begins."
        }
        "pace_consistency" => {
            "Repeat braking, apex and exit references while keeping lap times stable."
        }
        "braking_consistency" => {
            "Use fixed trackside references and begin braking at the same point each lap."
        }
        "racing_line_consistency" => "Repeat the same turn-in, apex and exit points on every lap.",
        _ => "Use repeatable inputs and reference points throughout the session.",
    }
}

// generates a title for the training plan based on the given metric title and coaching style
fn get_plan_title(metric_title: &str, style: CoachingStyle) -> String {
    match style {
        CoachingStyle::Motivational => format!("Build Your {metric_title}"),
        CoachingStyle::Balanced => format!("{metric_title} Development Plan"),
        CoachingStyle::Analytical => format!("{metric_title} Performance Program"),
    }
}

// generates a description for the training plan based on the metric, schedule and coaching style
fn get_plan_description(
    metric_title: &str,
    week_count: usize,
    durations: &[i32],
    style: CoachingStyle,
) -> String {
    let week_label = if week_count == 1 { "week" } else { "weeks" };
    let workout_count = durations.len();
    let workout_label = if workout_count == 1 {
        "workout"
    } else {
        "workouts"
    };
    let minimum_duration = durations.iter().min().copied().unwrap_or_default();
    let maximum_duration = durations.iter().max().copied().unwrap_or_default();
    let duration_text = if minimum_duration == maximum_duration {
        format!("{minimum_duration} minutes")
    } else {
        format!("{minimum_duration}-{maximum_duration} minutes")
    };

    let schedule =
        format!("{workout_count} {workout_label} per week, each lasting {duration_text}.");

    match style {
        CoachingStyle::Motivational => format!(
            "Build confidence in {metric_title} over {week_count} focused {week_label}. {schedule}"
        ),
        CoachingStyle::Balanced => format!(
            "A {week_count}-week plan focused on improving {metric_title}. {schedule}"
        ),
        CoachingStyle::Analytical => format!(
            "A structured {week_count}-week program targeting measurable {metric_title} improvement. {schedule}"
        ),
    }
}

// generates a title for a training week based on the given week number, stage and coaching style
fn get_week_title(week_number: i32, stage: &str, style: CoachingStyle) -> String {
    match style {
        CoachingStyle::Motivational => format!("Week {week_number}: Introducing {stage}"),
        CoachingStyle::Balanced => format!("Week {week_number}: {stage}"),
        CoachingStyle::Analytical => format!("Week {week_number}: {stage} Block"),
    }
}

// generates a description for a training week based on the given stage, objective and coaching style
fn get_week_description(stage: &str, objective: &str, style: CoachingStyle) -> String {
    match style {
        CoachingStyle::Motivational => {
            format!("Build momentum through the {stage} block. {objective}")
        }
        CoachingStyle::Balanced => {
            format!("Complete the {stage} block with repeatable technique. {objective}")
        }
        CoachingStyle::Analytical => {
            format!("Execute the {stage} block with controlled, repeatable inputs. {objective}")
        }
    }
}

// generates a title for a workout based on the given metric title, role and coaching style
fn get_workout_title(metric_title: &str, role: &str, style: CoachingStyle) -> String {
    match style {
        CoachingStyle::Motivational => format!("{metric_title}: {role} Challenge"),
        CoachingStyle::Balanced => format!("{metric_title}: {role}"),
        CoachingStyle::Analytical => format!("{metric_title}: {role}"),
    }
}

// generates a description for a workout based on the given role, duration and coaching style
fn get_workout_description(
    role: &str,
    layout_name: &Option<String>,
    duration: i32,
    style: CoachingStyle,
) -> String {
    let name = layout_name.clone().unwrap_or("any track".to_string());
    match style {
        CoachingStyle::Motivational => format!("Take on a {duration}-minute {role} session on {name} and build confidence with every clean repetition."),
        CoachingStyle::Balanced => format!("Complete a {duration}-minute {role} session on {name}."),
        CoachingStyle::Analytical => format!("Run a {duration}-minute {role} session on {name} and prioritise measurable repeatability."),
    }
}

// converts a metric name into a metric ID by replacing spaces with underscores
fn get_metric_id(metric_name: &str) -> String {
    metric_name.replace(' ', "_")
}

// returns the preferred layout categories for the given focus metric ID
fn get_preferred_layout_categories(focus_metric_id: &str) -> &'static [LayoutCategory] {
    match focus_metric_id {
        "steering_smoothness" => &[
            LayoutCategory::Technical,
            LayoutCategory::MediumSpeedCorners,
            LayoutCategory::HighSpeedCorners,
        ],
        "throttle_smoothness" => &[
            LayoutCategory::TractionFocused,
            LayoutCategory::SlowCorners,
            LayoutCategory::Chicanes,
        ],
        "pace_consistency" => &[
            LayoutCategory::Technical,
            LayoutCategory::TyreManagement,
            LayoutCategory::MediumSpeedCorners,
            LayoutCategory::HighSpeedCorners,
        ],
        "braking_consistency" => &[LayoutCategory::HeavyBraking, LayoutCategory::TrailBraking],
        "racing_line_consistency" => &[
            LayoutCategory::Technical,
            LayoutCategory::Chicanes,
            LayoutCategory::MediumSpeedCorners,
            LayoutCategory::HighSpeedCorners,
        ],
        _ => &[],
    }
}

// returns the ID of a training layout that matches the preferred categories for the given focus metric
fn select_training_layout(
    conn: &Connection,
    game_id: &str,
    car_class: &str,
    focus_metric_id: &str,
) -> Result<Option<String>, String> {
    let preferred_categories = get_preferred_layout_categories(focus_metric_id);

    if preferred_categories.is_empty() {
        return Ok(None);
    }

    let layout_categories = load_layout_categories()?;
    let database_layouts: HashSet<String> = conn
        .prepare("SELECT id FROM track_layouts")
        .map_err(|e| e.to_string())?
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;

    let session_counts = get_layout_session_counts_by_game_and_car_class(conn, game_id, car_class)?;

    // filter the layouts to only include those that are present in the database and have at least one matching preferred category
    let mut candidates: Vec<(String, i64, usize)> = layout_categories
        .into_iter()
        .filter(|(layout_id, _)| database_layouts.contains(layout_id))
        .filter_map(|(layout_id, categories)| {
            let matching_categories = categories
                .iter()
                .filter(|category| preferred_categories.contains(category))
                .count();

            (matching_categories > 0).then(|| {
                let session_count = *session_counts.get(&layout_id).unwrap_or(&0);
                (layout_id, session_count, matching_categories)
            })
        })
        .collect();

    // sort the layouts by the number of sessions (descending), then by the number of matching categories (descending),
    // and finally by layout ID (ascending)
    candidates.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| right.2.cmp(&left.2))
            .then_with(|| left.0.cmp(&right.0))
    });

    Ok(candidates.into_iter().next().map(|candidate| candidate.0))
}

// creates a training plan option for the given metric name
fn create_training_plan_option(metric_name: &str) -> TrainingPlanOption {
    let id = metric_name.replace(' ', "_");
    let title = display_metric_name(metric_name);
    let description = match metric_name {
        "steering smoothness" => "Improve your steering smoothness by practising deliberate inputs and reducing mid-corner corrections.".to_string(),
        "throttle smoothness" => "Improve your throttle smoothness by applying power progressively and avoiding unnecessary lifts.".to_string(),
        "pace consistency" => "Improve your pace consistency by practising repeatable braking, cornering and acceleration lap after lap.".to_string(),
        "braking consistency" => "Improve your braking consistency by using stable reference points and repeating each braking phase.".to_string(),
        "racing line consistency" => "Improve your racing line consistency by repeating the same turn-in, apex and exit points.".to_string(),
        _ => format!("Improve your {metric_name} through focused, repeatable practice."),
    };

    TrainingPlanOption {
        id,
        title,
        description,
    }
}

// returns the given metric name with the first letter capitalized
fn display_metric_name(metric_name: &str) -> String {
    let mut characters = metric_name.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::sessions::save_session;
    use crate::query::test_support::{
        database_with_connection, make_lap, make_session, make_training_plan, make_training_week,
        make_workout, state_with_connection,
    };
    use crate::structs::AnalysisMetrics;

    const TEST_LAYOUT_ID: &str = "6dc49cc9-df54-4c36-a524-9bbd028fb821";
    const SECOND_LAYOUT_ID: &str = "3709dbbb-b78e-4c9c-9b7a-c1346141cd09";

    /**
     * Creates an `AnalysisMetrics` instance with the specified parameters.
     *
     * # Arguments
     * * `name` - The name of the metric.
     * * `value` - The value of the metric.
     *
     * # Returns
     * * An `AnalysisMetrics` instance with the specified name and value and default values for other fields.
     */
    fn make_analysis_metrics(name: &str, value: i32) -> AnalysisMetrics {
        AnalysisMetrics {
            metrics_type: name.to_string(),
            value,
            raw_value: None,
            unit: None,
            confidence: 1.0,
            sample_count: 10,
        }
    }

    /**
     * Adds the necessary track-related tables to the database.
     *
     * # Arguments
     * * `conn` - The database connection.
     */
    fn add_track_tables(conn: &Connection) {
        conn.execute_batch(
            "CREATE TABLE tracks (
                id TEXT PRIMARY KEY, name TEXT, abbreviation TEXT, is_clockwise INTEGER
            );
            CREATE TABLE track_layouts (
                id TEXT PRIMARY KEY, track_id TEXT, name TEXT, length INTEGER, turns INTEGER
            );
            INSERT INTO tracks VALUES ('track-1', 'Test Track', 'test', 1);",
        )
        .unwrap();
    }

    /**
     * Adds a track layout to the database.
     *
     * # Arguments
     * * `conn` - The database connection.
     * * `id` - The ID of the track layout.
     * * `name` - The name of the track layout.
     */
    fn add_layout(conn: &Connection, id: &str, name: &str) {
        conn.execute(
            "INSERT INTO track_layouts VALUES (?1, 'track-1', ?2, 5000, 12)",
            [id, name],
        )
        .unwrap();
    }

    /**
     * Saves metric sessions for the specified track layout with the given score.
     *
     * # Arguments
     * * `conn` - The database connection.
     * * `layout_id` - The ID of the track layout.
     * * `score` - The score to be assigned to the metric sessions.
     */
    fn save_metric_sessions(conn: &mut Connection, layout_id: &str, score: i32) {
        for index in 0..3 {
            let mut session = make_session(
                &format!("metric-session-{index}"),
                &format!("2026-01-0{}T00:00:00Z", index + 1),
            );
            session.layout_id = layout_id.to_string();
            session.analysis_metrics = vec![make_analysis_metrics("pace consistency", score)];

            save_session(conn, session).unwrap();
        }
    }

    #[test]
    fn workout_matching_duration_and_timestamp_helpers_cover_boundaries() {
        assert!(workout_layout_matches("layout-1", None));
        assert!(workout_layout_matches("layout-1", Some("layout-1")));
        assert!(!workout_layout_matches("layout-1", Some("layout-2")));

        assert!(!exceeds_required_workout_duration(1_000, 60_999, 1).unwrap());
        assert!(exceeds_required_workout_duration(1_000, 61_000, 1).unwrap());
        assert!(exceeds_required_workout_duration(1_000, 1_000, 0).unwrap());
        assert!(exceeds_required_workout_duration(0, 0, -1)
            .unwrap_err()
            .contains("cannot be negative"));
        assert!(exceeds_required_workout_duration(2, 1, 0)
            .unwrap_err()
            .contains("timestamps are invalid"));

        assert_eq!(
            telemetry_timestamp_to_rfc3339(0).unwrap(),
            "1970-01-01T00:00:00+00:00"
        );
        assert!(telemetry_timestamp_to_rfc3339(u64::MAX)
            .unwrap_err()
            .contains("out of range"));
        assert!(telemetry_timestamp_to_rfc3339(i64::MAX as u64)
            .unwrap_err()
            .contains("invalid"));
    }

    #[test]
    fn workout_progress_uses_session_telemetry_duration_and_updates_the_saved_hierarchy() {
        let mut connection = database_with_connection();
        let plan = make_training_plan("progress-plan");
        let week = make_training_week("progress-week", &plan.id);
        let mut workout = make_workout("progress-workout", &week.id);
        workout.duration = 20;
        save_generated_training_plan(&connection, &plan, &[week], &[workout]).unwrap();

        let mut session = make_session("progress-session", "2026-01-02T12:00:00Z");
        session.laps = vec![
            make_lap("progress-lap-1", &session.id),
            make_lap("progress-lap-2", &session.id),
        ];
        save_session(&mut connection, session.clone()).unwrap();
        let db_connection = Arc::new(Mutex::new(connection));
        let first_timestamp = 1_767_355_200_000_u64;
        let last_timestamp = first_timestamp + 20 * 60_000;

        check_workout_progress_with_time_range(
            &db_connection,
            &session,
            |session_id| {
                assert_eq!(session_id, "progress-session");
                Ok(Some((first_timestamp, last_timestamp)))
            },
            || Ok(()),
        )
        .unwrap();

        let connection = db_connection.lock().unwrap();
        let (status, started_at, ended_at): (String, String, String) = connection
            .query_row(
                "SELECT status, started_at, ended_at FROM workouts WHERE id = 'progress-workout'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(status, "finished");
        assert_eq!(
            started_at,
            telemetry_timestamp_to_rfc3339(first_timestamp).unwrap()
        );
        assert!(!ended_at.is_empty());
        assert_eq!(
            connection
                .query_row(
                    "SELECT status FROM training_weeks WHERE id = 'progress-week'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            "finished"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT status FROM training_plans WHERE id = 'progress-plan'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            "finished"
        );
    }

    #[test]
    fn workout_progress_skips_completion_when_the_pending_workout_changes() {
        let mut connection = database_with_connection();
        let plan = make_training_plan("race-plan");
        let week = make_training_week("race-week", &plan.id);
        let first_workout = make_workout("race-workout-1", &week.id);
        let mut second_workout = make_workout("race-workout-2", &week.id);
        second_workout.order_number = 2;
        save_generated_training_plan(
            &connection,
            &plan,
            &[week],
            &[first_workout, second_workout],
        )
        .unwrap();

        let mut session = make_session("race-session", "2026-01-02T12:00:00Z");
        session.laps = vec![
            make_lap("race-lap-1", &session.id),
            make_lap("race-lap-2", &session.id),
        ];
        save_session(&mut connection, session.clone()).unwrap();
        let db_connection = Arc::new(Mutex::new(connection));
        let changed_connection = Arc::clone(&db_connection);

        check_workout_progress_with_time_range(
            &db_connection,
            &session,
            |_| Ok(Some((1_767_355_200_000, 1_767_356_400_000))),
            move || {
                changed_connection
                    .lock()
                    .map_err(|_| "Database lock was poisoned".to_string())?
                    .execute(
                        "UPDATE workouts SET status = 'finished' WHERE id = 'race-workout-1'",
                        [],
                    )
                    .map_err(|error| error.to_string())?;
                Ok(())
            },
        )
        .unwrap();

        let connection = db_connection.lock().unwrap();
        assert_eq!(
            connection
                .query_row(
                    "SELECT status FROM workouts WHERE id = 'race-workout-2'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            "not started"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT status FROM training_weeks WHERE id = 'race-week'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            "not started"
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT status FROM training_plans WHERE id = 'race-plan'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            "not started"
        );
    }

    #[test]
    fn embedded_configuration_loads_and_car_classes_are_validated() {
        let car_classes = load_car_classes().unwrap();
        assert!(car_classes["ACC"].contains(&"GT3".to_string()));
        assert!(!load_layout_categories().unwrap().is_empty());

        let conn = database_with_connection();
        assert!(validate_car_class(&conn, &"game-1".to_string(), "GT3").is_ok());
        assert!(
            validate_car_class(&conn, &"game-1".to_string(), "Unsupported")
                .unwrap_err()
                .contains("not supported")
        );

        conn.execute(
            "UPDATE games SET abbreviation = 'UNKNOWN' WHERE id = 'game-1'",
            [],
        )
        .unwrap();

        assert!(validate_car_class(&conn, &"game-1".to_string(), "GT3")
            .unwrap_err()
            .contains("No car classes are configured"));
        assert!(validate_car_class(&conn, &"missing".to_string(), "GT3").is_err());
    }

    #[test]
    fn stages_durations_roles_objectives_and_categories_cover_every_variant() {
        assert_eq!(get_week_stages(40).len(), 4);
        assert_eq!(get_week_stages(41).len(), 3);
        assert_eq!(get_week_stages(60).len(), 3);
        assert_eq!(get_week_stages(61).len(), 2);
        assert_eq!(get_week_stages(79).len(), 2);
        assert_eq!(get_week_stages(80), vec!["Maintenance"]);

        assert_eq!(
            get_workout_durations(TrainingIntensity::Light, 1),
            vec![15, 20, 25]
        );
        assert_eq!(
            get_workout_durations(TrainingIntensity::Light, 2),
            vec![20, 25]
        );
        assert_eq!(
            get_workout_durations(TrainingIntensity::Medium, 2),
            vec![30, 35, 40]
        );
        assert_eq!(
            get_workout_durations(TrainingIntensity::Intense, 2),
            vec![45, 50, 60]
        );
        assert_eq!(
            get_workout_durations(TrainingIntensity::Dev, 1),
            vec![5, 5, 5]
        );

        assert_eq!(get_workout_role(0, 3, false), "Technique Drill");
        assert_eq!(get_workout_role(1, 3, false), "Consistency Run");
        assert_eq!(get_workout_role(1, 3, true), "Validation Run");
        assert_eq!(get_workout_role(2, 3, false), "Validation Run");

        for metric_id in [
            "steering_smoothness",
            "throttle_smoothness",
            "pace_consistency",
            "braking_consistency",
            "racing_line_consistency",
            "unknown",
        ] {
            assert!(!get_technical_objective(metric_id).is_empty());
        }

        assert_eq!(
            get_preferred_layout_categories("steering_smoothness").len(),
            3
        );
        assert_eq!(
            get_preferred_layout_categories("throttle_smoothness").len(),
            3
        );
        assert_eq!(get_preferred_layout_categories("pace_consistency").len(), 4);
        assert_eq!(
            get_preferred_layout_categories("braking_consistency").len(),
            2
        );
        assert_eq!(
            get_preferred_layout_categories("racing_line_consistency").len(),
            4
        );
        assert!(get_preferred_layout_categories("unknown").is_empty());
    }

    #[test]
    fn plan_week_and_workout_copy_covers_all_coaching_styles() {
        for style in [
            CoachingStyle::Motivational,
            CoachingStyle::Balanced,
            CoachingStyle::Analytical,
        ] {
            assert!(!get_plan_title("Pace consistency", style).is_empty());
            assert!(!get_plan_description("Pace consistency", 2, &[20, 30], style).is_empty());
            assert!(!get_week_title(1, "Fundamentals", style).is_empty());
            assert!(!get_week_description("Fundamentals", "Objective.", style).is_empty());
            assert!(!get_workout_title("Pace consistency", "Technique Drill", style).is_empty());
            assert!(!get_workout_description(
                "Technique Drill",
                &Some("Spa".to_string()),
                20,
                style
            )
            .is_empty());
        }

        assert!(
            get_plan_description("Pace consistency", 1, &[20], CoachingStyle::Balanced)
                .contains("1-week")
        );
        assert!(
            get_plan_description("Pace consistency", 1, &[], CoachingStyle::Balanced)
                .contains("0 minutes")
        );
        assert!(
            get_workout_description("Validation Run", &None, 20, CoachingStyle::Balanced)
                .contains("any track")
        );
    }

    #[test]
    fn training_weeks_generate_expected_schedule_and_workout_roles() {
        let (weeks, workouts) = generate_training_weeks(
            "plan-1",
            &["Fundamentals", "Evaluation"],
            &[20, 25, 30],
            &Some("layout-1".to_string()),
            &Some("Spa".to_string()),
            "2026-01-01T00:00:00Z",
            "Pace consistency",
            "Repeat references.",
            CoachingStyle::Balanced,
        );

        assert_eq!(weeks.len(), 2);
        assert_eq!(workouts.len(), 6);
        assert_eq!(weeks[0].week_number, 1);
        assert_eq!(weeks[1].week_number, 2);
        assert_eq!(workouts[0].layout_id.as_deref(), Some("layout-1"));
        assert!(workouts[0].name.contains("Technique Drill"));
        assert!(workouts[1].name.contains("Consistency Run"));
        assert!(workouts[4].name.contains("Validation Run"));
        assert!(weeks[0].scheduled_start_date < weeks[1].scheduled_start_date);
    }

    #[test]
    fn focus_metric_trend_uses_confidence_weighted_recent_halves() {
        let samples = |values: &[(i32, f32)]| {
            values
                .iter()
                .map(|(value, confidence)| AnalysisMetrics {
                    metrics_type: "pace consistency".into(),
                    value: *value,
                    raw_value: None,
                    unit: None,
                    confidence: *confidence,
                    sample_count: 1,
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(
            calculate_focus_metric_trend(&samples(&[(80, 1.0); 3])),
            None
        );
        assert_eq!(
            calculate_focus_metric_trend(&samples(&[(70, 1.0), (70, 1.0), (60, 1.0), (60, 1.0),]))
                .as_deref(),
            Some("improving")
        );
        assert_eq!(
            calculate_focus_metric_trend(&samples(&[(50, 1.0), (50, 1.0), (60, 1.0), (60, 1.0),]))
                .as_deref(),
            Some("declining")
        );
        assert_eq!(
            calculate_focus_metric_trend(&samples(&[(62, 1.0), (60, 0.5), (60, 1.0), (60, 0.5),]))
                .as_deref(),
            Some("stable")
        );
    }

    #[test]
    fn training_plan_ai_output_is_trimmed_and_requires_the_exact_draft_hierarchy() {
        let draft = TrainingPlanDraftV1 {
            plan_id: "plan-1".into(),
            current_name: "Plan".into(),
            current_description: None,
            weeks: vec![TrainingWeekDraftV1 {
                week_id: "week-1".into(),
                week_number: 1,
                current_name: "Week".into(),
                current_description: None,
                scheduled_start_date: "2026-01-01".into(),
                scheduled_end_date: "2026-01-07".into(),
                workouts: vec![TrainingWorkoutDraftV1 {
                    workout_id: "workout-1".into(),
                    order_number: 1,
                    current_name: "Workout".into(),
                    current_description: None,
                    duration_minutes: 20,
                    layout_id: None,
                }],
            }],
        };
        let output = TrainingPlanAiOutput {
            plan_name: "  Personal plan  ".into(),
            plan_description: "  Description  ".into(),
            weeks: vec![crate::structs::TrainingPlanAiWeekEnhancement {
                week_id: "week-1".into(),
                description: "  Week description  ".into(),
                objective: "  Objective  ".into(),
                workouts: vec![crate::structs::TrainingPlanAiWorkoutEnhancement {
                    workout_id: "workout-1".into(),
                    instructions: "  Instructions  ".into(),
                    success_criteria: "  Complete five clean laps  ".into(),
                }],
            }],
        };

        let validated = validate_training_plan_ai_output(output.clone(), &draft).unwrap();
        assert_eq!(validated.plan_name, "Personal plan");
        assert_eq!(validated.weeks[0].workouts[0].instructions, "Instructions");

        let mut wrong_id = output.clone();
        wrong_id.weeks[0].workouts[0].workout_id = "other".into();
        assert_eq!(
            validate_training_plan_ai_output(wrong_id, &draft)
                .unwrap_err()
                .code,
            "validation_failed"
        );

        let mut empty_text = output;
        empty_text.weeks[0].objective = "   ".into();
        assert!(validate_training_plan_ai_output(empty_text, &draft).is_err());
    }

    #[test]
    fn metric_display_and_training_options_cover_known_and_fallback_names() {
        assert_eq!(get_metric_id("pace consistency"), "pace_consistency");
        assert_eq!(display_metric_name("pace consistency"), "Pace consistency");
        assert_eq!(display_metric_name(""), "");

        for metric_name in [
            "steering smoothness",
            "throttle smoothness",
            "pace consistency",
            "braking consistency",
            "racing line consistency",
            "custom metric",
        ] {
            let option = create_training_plan_option(metric_name);
            assert_eq!(option.id, metric_name.replace(' ', "_"));
            assert!(!option.title.is_empty());
            assert!(!option.description.is_empty());
        }
    }

    #[test]
    fn layout_selection_handles_no_preference_schema_errors_and_ranked_candidates() {
        assert_eq!(
            select_training_layout(
                &Connection::open_in_memory().unwrap(),
                "game-1",
                "GT3",
                "unknown"
            )
            .unwrap(),
            None
        );
        assert!(select_training_layout(
            &Connection::open_in_memory().unwrap(),
            "game-1",
            "GT3",
            "pace_consistency"
        )
        .is_err());

        let conn = database_with_connection();
        add_track_tables(&conn);
        add_layout(&conn, TEST_LAYOUT_ID, "First");
        add_layout(&conn, SECOND_LAYOUT_ID, "Second");
        conn.execute(
            "INSERT INTO sessions (id, game_id, layout_id, car_id)
             VALUES ('layout-session-1', 'game-1', ?1, 'car-1'),
                    ('layout-session-2', 'game-1', ?1, 'car-1')",
            [SECOND_LAYOUT_ID],
        )
        .unwrap();

        assert_eq!(
            select_training_layout(&conn, "game-1", "GT3", "pace_consistency").unwrap(),
            Some(SECOND_LAYOUT_ID.to_string())
        );
    }

    #[test]
    fn plan_options_and_generation_save_a_complete_development_plan() {
        let mut conn = database_with_connection();
        add_track_tables(&conn);
        add_layout(&conn, TEST_LAYOUT_ID, "Development Layout");
        save_metric_sessions(&mut conn, TEST_LAYOUT_ID, 35);

        let state = state_with_connection(conn);

        let options =
            get_training_plan_options(&state, "game-1".to_string(), "GT3".to_string()).unwrap();
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].id, "pace_consistency");

        let generated = generate_training_plan(
            &state,
            "game-1".to_string(),
            "GT3".to_string(),
            "pace_consistency".to_string(),
            CoachingStyle::Balanced,
            TrainingIntensity::Dev,
        )
        .unwrap();
        assert_eq!(generated.weeks.len(), 1);
        assert_eq!(generated.workouts.len(), 3);
        assert!(generated
            .workouts
            .iter()
            .all(|workout| workout.duration == 5));
        assert_eq!(
            generated.workouts[0].layout_id.as_deref(),
            Some(TEST_LAYOUT_ID)
        );
        assert_eq!(
            generated.training_plan.focus_metric_baseline_score,
            Some(35)
        );
        let enhancement = query::training::get_training_plan_ai_enhancement(
            &state,
            generated.training_plan.id.clone(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(enhancement.status, TrainingPlanAiStatus::Pending);

        let error = generate_training_plan(
            &state,
            "game-1".to_string(),
            "GT3".to_string(),
            "pace_consistency".to_string(),
            CoachingStyle::Balanced,
            TrainingIntensity::Medium,
        )
        .unwrap_err();
        assert!(error.contains("already exists"));
    }

    #[test]
    fn plan_generation_rejects_unsupported_classes_and_unavailable_metrics() {
        let mut unsupported = database_with_connection();
        assert!(generate_and_save_training_plan(
            &mut unsupported,
            &"game-1".to_string(),
            "Unsupported",
            "pace_consistency",
            CoachingStyle::Balanced,
            TrainingIntensity::Medium,
            default_model_provenance(),
        )
        .unwrap_err()
        .contains("not supported"));

        let mut unavailable = database_with_connection();
        assert!(generate_and_save_training_plan(
            &mut unavailable,
            &"game-1".to_string(),
            "GT3",
            "pace_consistency",
            CoachingStyle::Balanced,
            TrainingIntensity::Medium,
            default_model_provenance(),
        )
        .unwrap_err()
        .contains("not available"));
    }

    #[test]
    fn cancelling_and_marking_results_validate_every_plan_status() {
        let conn = database_with_connection();

        for (id, status) in [
            ("active", "not started"),
            ("cancelled", "cancelled"),
            ("finished", "finished"),
            ("paused", "paused"),
        ] {
            let mut plan = make_training_plan(id);
            plan.status = status.to_string();

            save_generated_training_plan(&conn, &plan, &[], &[]).unwrap();
        }

        let state = state_with_connection(conn);

        cancel_training_plan(&state, "active".to_string()).unwrap();
        assert!(cancel_training_plan(&state, "active".to_string())
            .unwrap_err()
            .contains("already cancelled"));
        assert!(cancel_training_plan(&state, "cancelled".to_string())
            .unwrap_err()
            .contains("already cancelled"));
        assert!(cancel_training_plan(&state, "finished".to_string())
            .unwrap_err()
            .contains("already finished"));
        assert!(cancel_training_plan(&state, "paused".to_string())
            .unwrap_err()
            .contains("cannot be cancelled"));

        mark_training_plan_result_seen(&state, "finished".to_string()).unwrap();
        assert!(
            mark_training_plan_result_seen(&state, "cancelled".to_string())
                .unwrap_err()
                .contains("is not finished")
        );
        assert!(mark_training_plan_result_seen(&state, "missing".to_string()).is_err());
    }

    #[test]
    fn finished_plan_score_resolution_handles_absent_metrics_and_available_scores() {
        let no_plan = Arc::new(Mutex::new(database_with_connection()));
        let target = make_session("target", "2026-01-01T00:00:00Z");

        resolve_finished_training_plan_score(&no_plan, &target).unwrap();

        let no_score_conn = database_with_connection();
        let mut no_score_plan = make_training_plan("no-score");
        no_score_plan.status = "finished".to_string();
        no_score_plan.ended_at = Some("2026-01-05T00:00:00Z".to_string());

        save_generated_training_plan(&no_score_conn, &no_score_plan, &[], &[]).unwrap();

        let no_score = Arc::new(Mutex::new(no_score_conn));

        resolve_finished_training_plan_score(&no_score, &target).unwrap();

        let stored_score: Option<i32> = no_score
            .lock()
            .unwrap()
            .query_row(
                "SELECT focus_metric_final_score FROM training_plans WHERE id = 'no-score'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored_score, None);

        let mut scored_conn = database_with_connection();

        save_metric_sessions(&mut scored_conn, "layout-1", 72);

        let mut scored_plan = make_training_plan("scored");
        scored_plan.status = "finished".to_string();
        scored_plan.ended_at = Some("2026-01-05T00:00:00Z".to_string());

        save_generated_training_plan(&scored_conn, &scored_plan, &[], &[]).unwrap();

        let scored = Arc::new(Mutex::new(scored_conn));

        resolve_finished_training_plan_score(&scored, &target).unwrap();

        let stored_score: Option<i32> = scored
            .lock()
            .unwrap()
            .query_row(
                "SELECT focus_metric_final_score FROM training_plans WHERE id = 'scored'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored_score, Some(72));
    }

    #[test]
    fn state_backed_training_operations_report_poisoned_database_locks() {
        let state = state_with_connection(database_with_connection());

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = state.db_connection.lock().unwrap();
            panic!("poison training database lock");
        }));

        assert_eq!(
            get_training_plan_options(&state, "game-1".to_string(), "GT3".to_string()).unwrap_err(),
            "Database lock was poisoned"
        );
        assert_eq!(
            generate_training_plan(
                &state,
                "game-1".to_string(),
                "GT3".to_string(),
                "pace_consistency".to_string(),
                CoachingStyle::Balanced,
                TrainingIntensity::Medium,
            )
            .unwrap_err(),
            "Database lock was poisoned"
        );
        assert_eq!(
            cancel_training_plan(&state, "plan".to_string()).unwrap_err(),
            "Database lock was poisoned"
        );
        assert_eq!(
            mark_training_plan_result_seen(&state, "plan".to_string()).unwrap_err(),
            "Database lock was poisoned"
        );
        assert_eq!(
            resolve_finished_training_plan_score(
                &state.db_connection,
                &make_session("target", "2026-01-01T00:00:00Z")
            )
            .unwrap_err(),
            "Database lock was poisoned"
        );
    }
}
