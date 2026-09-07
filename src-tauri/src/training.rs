use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};
use rusqlite::Connection;
use tauri::{AppHandle, State};
use chrono::{DateTime, Duration, Local, Utc};
use uuid::Uuid;

use crate::query;
use query::{
    cars::get_car_class_by_id,
    games::get_game_by_id,
    sessions::{get_layout_session_counts_by_game_and_car_class, is_session_analysis_completed},
    training::{
        complete_workout_and_update_progress, get_aggregated_metric_score,
        get_next_pending_workout, get_training_plan_option_metrics, get_training_plan_status,
        get_unscored_finished_plan, is_active_plan_exists,
        save_generated_training_plan, set_training_plan_cancelled,
        set_training_plan_result_seen,
        set_training_plan_final_score,
    },
    track_layouts::get_track_layout_by_id,
    tracks::get_track_by_id
};

use crate::structs;
use structs::{
    AppState, CoachingStyle, GeneratedTrainingPlan, LayoutCategory, Session,
    TrainingIntensity, TrainingPlan, TrainingPlanOption, TrainingWeek, Workout,
};

use crate::telemetry;
use telemetry::get_session_telemetry_time_range;

type CarClasses = HashMap<String, Vec<String>>;
type LayoutCategories = HashMap<String, Vec<LayoutCategory>>;

const REQUIRED_LAP_COUNT: usize = 2;

// spawns an asynchronous task to check the progress of a workout
pub(crate) fn spawn_workout_progress_check(app_handle: AppHandle, db_connection: Arc<Mutex<Connection>>, session: Session) {
    tauri::async_runtime::spawn(async move {
        let result = tauri::async_runtime::spawn_blocking(move || {
            check_workout_progress(&app_handle, &db_connection, &session)
        })
        .await;

        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!("Workout progress check failed: {error}"),
            Err(error) => eprintln!("Workout progress task failed: {error}"),
        }
    });
}

// checks the progress of a workout with the given session and updates the training plan accordingly
fn check_workout_progress(app_handle: &AppHandle, db_connection: &Arc<Mutex<Connection>>, session: &Session) -> Result<(), String> {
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
        let conn = db_connection.lock()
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
    let Some((first_timestamp, last_timestamp)) = get_session_telemetry_time_range(app_handle, &session.id)?
    else {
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

    let mut conn = db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    let transaction = conn.transaction()
        .map_err(|e| e.to_string())?;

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
    transaction.commit().map_err(|e| e.to_string())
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
    let timestamp = i64::try_from(timestamp)
        .map_err(|_| "Telemetry timestamp is out of range".to_string())?;

    DateTime::<Utc>::from_timestamp_millis(timestamp)
        .ok_or_else(|| "Telemetry timestamp is invalid".to_string())
        .map(|value| value.to_rfc3339())
}

// resolves and sets the final score for a finished training plan associated with the given session
pub(crate) fn resolve_finished_training_plan_score(db_connection: &Arc<Mutex<Connection>>, session: &Session) -> Result<(), String> {
    let mut conn = db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    let transaction = conn.transaction()
        .map_err(|e| e.to_string())?;

    let car_class = get_car_class_by_id(&transaction, &session.car_id)?;

    // get the unscored finished training plan's ID and focus metric ID for the current session
    let Some((training_plan_id, focus_metric_id)) = get_unscored_finished_plan(
        &transaction,
        &session.game_id,
        &car_class,
        &session.ended_at,
    )? else {
        // if there is no unscored finished plan, simply commit the transaction
        transaction.commit().map_err(|e| e.to_string())?;
        return Ok(());
    };

    // get the aggregated metric score for the focus metric of the current session
    let Some(score) = get_aggregated_metric_score(
        &transaction,
        &session.game_id,
        &car_class,
        &focus_metric_id,
    )? else {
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
pub(crate) fn validate_car_class(conn: &Connection, game_id: &String, car_class: &str) -> Result<(), String> {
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

#[tauri::command]
pub fn get_training_plan_options(state: State<'_, AppState>, game_id: String, car_class: String) -> Result<Vec<TrainingPlanOption>, String> {
    let conn = state.db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    let option_metrics = get_training_plan_option_metrics(&conn, &game_id, &car_class)?;

    Ok(option_metrics
        .into_iter()
        .map(|metric| create_training_plan_option(&metric.name))
        .collect())
}

#[tauri::command]
pub fn generate_training_plan(
    state: State<'_, AppState>,
    game_id: String,
    car_class: String,
    focus_metric_id: String,
    coaching_style: CoachingStyle,
    training_plan_intensity: TrainingIntensity,
) -> Result<GeneratedTrainingPlan, String> {
    if training_plan_intensity == TrainingIntensity::Dev && !cfg!(debug_assertions) {
        return Err("The dev training intensity is only available in debug builds".to_string());
    }

    let mut conn = state.db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    generate_and_save_training_plan(
        &mut conn,
        &game_id,
        &car_class,
        &focus_metric_id,
        coaching_style,
        training_plan_intensity,
    )
}

#[tauri::command]
pub fn cancel_training_plan(state: State<'_, AppState>, training_plan_id: String) -> Result<(), String> {
    let mut conn = state.db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    let transaction = conn.transaction()
        .map_err(|error| error.to_string())?;

    // check the current status of the training plan to ensure it can be cancelled
    // if the status is "cancelled" or "finished", return an error indicating that the plan cannot be cancelled
    let status = get_training_plan_status(&transaction, &training_plan_id)?;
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
    set_training_plan_cancelled(&transaction, &training_plan_id, &current_time)?;

    // commit the transaction on success to persist the changes to the database
    transaction.commit()
        .map_err(|error| error.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn mark_training_plan_result_seen(state: State<'_, AppState>, training_plan_id: String) -> Result<(), String> {
    let conn = state.db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    // check the current status of the training plan to ensure it can be marked as seen
    let status = get_training_plan_status(&conn, &training_plan_id)?;

    if status != "finished" {
        return Err(format!(
            "Training plan '{training_plan_id}' is not finished"
        ));
    }

    set_training_plan_result_seen(
        &conn,
        &training_plan_id,
        &Utc::now().to_rfc3339(),
    )
}

// generates a new training plan and saves it to the database
// this method also returns the generated training plan, weeks and workouts for immediate use in the frontend
fn generate_and_save_training_plan(
    conn: &mut Connection,
    game_id: &String,
    car_class: &str,
    focus_metric_id: &str,
    coaching_style: CoachingStyle,
    training_plan_intensity: TrainingIntensity,
) -> Result<GeneratedTrainingPlan, String> {
    // start a database transaction to ensure that all inserts are atomic and can be rolled back in case of an error
    let transaction = conn.transaction()
        .map_err(|error| error.to_string())?;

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
    let plan_description = get_plan_description(
        &metric_title,
        week_stages.len(),
        &durations,
        coaching_style,
    );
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

    // save the generated training plan, weeks and workouts to the database inside the transaction
    save_generated_training_plan(&transaction, &training_plan, &weeks, &workouts)?;

    // commit the transaction on success to persist the changes to the database
    transaction.commit()
        .map_err(|error| error.to_string())?;

    // return the generated training plan, weeks and workouts for immediate use in the frontend
    Ok(GeneratedTrainingPlan {
        training_plan,
        weeks,
        workouts,
    })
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
            let workout_description = get_workout_description(
                role,
                layout_name,
                *duration,
                coaching_style,
            );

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
    let workout_label = if workout_count == 1 { "workout" } else { "workouts" };
    let minimum_duration = durations.iter().min().copied().unwrap_or_default();
    let maximum_duration = durations.iter().max().copied().unwrap_or_default();
    let duration_text = if minimum_duration == maximum_duration {
        format!("{minimum_duration} minutes")
    } else {
        format!("{minimum_duration}-{maximum_duration} minutes")
    };

    let schedule = format!(
        "{workout_count} {workout_label} per week, each lasting {duration_text}."
    );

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
fn get_workout_description(role: &str, layout_name: &Option<String>, duration: i32, style: CoachingStyle) -> String {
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
        "braking_consistency" => &[
            LayoutCategory::HeavyBraking,
            LayoutCategory::TrailBraking
        ],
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
fn select_training_layout(conn: &Connection, game_id: &str, car_class: &str, focus_metric_id: &str) -> Result<Option<String>, String> {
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
