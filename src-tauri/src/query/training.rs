use chrono::{Duration, Utc};
use rusqlite::{params, types::Type, Connection, OptionalExtension, Row};
use std::collections::{HashMap, HashSet};

use crate::structs;
use structs::{
    AggregatedMetric, AiErrorDetails, AiProvenance, AnalysisFeedback, AnalysisFeedbackGroup,
    AnalysisMetrics, AppState, DailyChallenge, MetricAccumulator, OverallScores, PendingWorkout,
    RecentSessionMetrics, TrainingPlan, TrainingPlanAiEnhancement, TrainingPlanAiOutput,
    TrainingPlanAiStatus, TrainingWeek, Workout,
};

use crate::local_model::ModelProvenance;
use crate::training;
use training::validate_car_class;

const OVERALL_FEEDBACK_SESSION_LIMIT: usize = 50; // maximum number of sessions (the latest ones) to be considered for overall feedback
const MINIMUM_SESSION_COUNT: usize = 3; // minimum number of sessions required to create overall feedback
const RECENCY_DECAY: f64 = 0.98; // decay factor applied to the weight of each session based on its age (older sessions have less influence)
const STRENGTH_THRESHOLD: i32 = 80; // minimum score for a metric to be considered a strength
const WEAKNESS_THRESHOLD: i32 = 60; // maximum score for a metric to be considered a weakness
const BASE_OVERALL_SCORE: f64 = 500.0; // base score for the overall skill score calculation
const SKILL_SCORE_MULTIPLIER: f64 = 15.0; // multiplier for the confidence-weighted score in the overall skill score calculation
const CONSISTENCY_METRICS: [&str; 3] = [
    "pace consistency",
    "braking consistency",
    "racing line consistency",
];

/** Columns for the training plan AI enhancements table */
const TRAINING_PLAN_AI_COLUMNS: &str = "training_plan_id, status, generation_id, runtime_request_id, output_json, error_json, model_id, model_revision, model_sha256, quantization, prompt_version, reasoning_mode, sampling_seed, requested_at, completed_at, latency_ms, load_duration_ms, generation_duration_ms, prompt_tokens, completion_tokens";

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FeedbackDetailLevel {
    Brief,
    Balanced,
    Detailed,
}

pub fn get_all_training_plans(state: &AppState) -> Result<Vec<TrainingPlan>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, user_id, game_id, car_class, focus_metric_id, focus_metric_baseline_score, focus_metric_final_score, is_result_seen, name, description, status, created_at, last_updated_at, started_at, ended_at FROM training_plans")
        .map_err(|e| e.to_string())?;

    let training_plans = statement
        .query_map([], |row| {
            Ok(TrainingPlan {
                id: row.get(0)?,
                user_id: row.get(1)?,
                game_id: row.get(2)?,
                car_class: row.get(3)?,
                focus_metric_id: row.get(4)?,
                focus_metric_baseline_score: row.get(5)?,
                focus_metric_final_score: row.get(6)?,
                is_result_seen: row.get(7)?,
                name: row.get(8)?,
                description: row.get(9)?,
                status: row.get(10)?,
                created_at: row.get(11)?,
                last_updated_at: row.get(12)?,
                started_at: row.get(13)?,
                ended_at: row.get(14)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(training_plans)
}

pub fn get_all_training_weeks(state: &AppState) -> Result<Vec<TrainingWeek>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, training_id, week_number, name, description, status, scheduled_start_date, scheduled_end_date, last_updated_at, started_at, ended_at FROM training_weeks")
        .map_err(|e| e.to_string())?;

    let training_weeks = statement
        .query_map([], |row| {
            Ok(TrainingWeek {
                id: row.get(0)?,
                training_id: row.get(1)?,
                week_number: row.get(2)?,
                name: row.get(3)?,
                description: row.get(4)?,
                status: row.get(5)?,
                scheduled_start_date: row.get(6)?,
                scheduled_end_date: row.get(7)?,
                last_updated_at: row.get(8)?,
                started_at: row.get(9)?,
                ended_at: row.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(training_weeks)
}

pub fn get_all_workouts(state: &AppState) -> Result<Vec<Workout>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, training_week_id, order_number, name, description, duration, layout_id, status, last_updated_at, started_at, ended_at FROM workouts")
        .map_err(|e| e.to_string())?;

    let workouts = statement
        .query_map([], |row| {
            Ok(Workout {
                id: row.get(0)?,
                training_week_id: row.get(1)?,
                order_number: row.get(2)?,
                name: row.get(3)?,
                description: row.get(4)?,
                duration: row.get(5)?,
                layout_id: row.get(6)?,
                status: row.get(7)?,
                last_updated_at: row.get(8)?,
                started_at: row.get(9)?,
                ended_at: row.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(workouts)
}

pub fn get_all_daily_challenges(state: &AppState) -> Result<Vec<DailyChallenge>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, name, description, type, layout_id, target_value, current_value, last_updated_at FROM daily_challenges")
        .map_err(|e| e.to_string())?;

    let daily_challenges = statement
        .query_map([], |row| {
            Ok(DailyChallenge {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                challenge_type: row.get(3)?,
                layout_id: row.get(4)?,
                target_value: row.get(5)?,
                current_value: row.get(6)?,
                last_updated_at: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(daily_challenges)
}

pub fn get_all_training_plan_ai_enhancements(
    state: &AppState,
) -> Result<Vec<TrainingPlanAiEnhancement>, String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    let mut statement = conn
        .prepare(&format!(
            "SELECT {TRAINING_PLAN_AI_COLUMNS} FROM training_plan_ai_enhancements ORDER BY requested_at"
        ))
        .map_err(|e| e.to_string())?;

    let enhancements = statement
        .query_map([], training_plan_ai_enhancement_from_row)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(enhancements)
}

/** Retrieves a specific training plan AI enhancement by its training plan ID. */
pub fn get_training_plan_ai_enhancement(
    state: &AppState,
    training_plan_id: String,
) -> Result<Option<TrainingPlanAiEnhancement>, String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    get_training_plan_ai_enhancement_by_id(&conn, &training_plan_id)
}

pub(crate) fn get_training_plan_ai_enhancement_by_id(
    conn: &Connection,
    training_plan_id: &str,
) -> Result<Option<TrainingPlanAiEnhancement>, String> {
    conn.query_row(
        &format!(
            "SELECT {TRAINING_PLAN_AI_COLUMNS} FROM training_plan_ai_enhancements WHERE training_plan_id = ?1"
        ),
        [training_plan_id],
        training_plan_ai_enhancement_from_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

/** Converts a database row into a `TrainingPlanAiEnhancement` instance. */
fn training_plan_ai_enhancement_from_row(
    row: &Row<'_>,
) -> rusqlite::Result<TrainingPlanAiEnhancement> {
    let status_text = row.get::<_, String>(1)?;
    let status = TrainingPlanAiStatus::try_from(status_text.as_str())
        .map_err(|e| invalid_stored_ai_value(1, e))?;

    let output_json = row.get::<_, Option<String>>(4)?;
    let output = output_json
        .as_deref()
        .map(|json| {
            serde_json::from_str::<TrainingPlanAiOutput>(json)
                .map_err(|e| invalid_stored_ai_value(4, e.to_string()))
        })
        .transpose()?;

    let error_json = row.get::<_, Option<String>>(5)?;
    let error = error_json
        .as_deref()
        .map(|json| {
            serde_json::from_str::<AiErrorDetails>(json)
                .map_err(|e| invalid_stored_ai_value(5, e.to_string()))
        })
        .transpose()?;

    Ok(TrainingPlanAiEnhancement {
        training_plan_id: row.get(0)?,
        status,
        generation_id: row.get(2)?,
        runtime_request_id: row.get(3)?,
        output,
        error,
        provenance: AiProvenance {
            model_id: row.get(6)?,
            model_revision: row.get(7)?,
            model_sha256: row.get(8)?,
            quantization: row.get(9)?,
            prompt_version: row.get(10)?,
            reasoning_mode: row.get(11)?,
            sampling_seed: optional_u32(row, 12)?,
            requested_at: row.get(13)?,
            completed_at: row.get(14)?,
            latency_ms: optional_u64(row, 15)?,
            load_duration_ms: optional_u64(row, 16)?,
            generation_duration_ms: optional_u64(row, 17)?,
            prompt_tokens: optional_u32(row, 18)?,
            completion_tokens: optional_u32(row, 19)?,
        },
    })
}

/** Returns a `rusqlite::Error` indicating an invalid stored AI value at the given column index. */
fn invalid_stored_ai_value(index: usize, message: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        index,
        Type::Text,
        Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            message,
        )),
    )
}

/** Returns an `Option<u64>` from the given row and column index, handling conversion from `i64`. */
fn optional_u64(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<u64>> {
    row.get::<_, Option<i64>>(index)?
        .map(|value| {
            u64::try_from(value).map_err(|e| invalid_stored_ai_value(index, e.to_string()))
        })
        .transpose()
}

/** Returns an `Option<u32>` from the given row and column index, handling conversion from `i64`. */
fn optional_u32(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<u32>> {
    row.get::<_, Option<i64>>(index)?
        .map(|value| {
            u32::try_from(value).map_err(|e| invalid_stored_ai_value(index, e.to_string()))
        })
        .transpose()
}

pub(crate) fn save_pending_training_plan_ai_enhancement(
    conn: &Connection,
    training_plan_id: &str,
    generation_id: &str,
    model: &ModelProvenance,
    prompt_version: &str,
    reasoning_mode: &str,
    sampling_seed: Option<u32>,
    requested_at: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO training_plan_ai_enhancements (
            training_plan_id, status, generation_id, model_id, model_revision,
            model_sha256, quantization, prompt_version, reasoning_mode,
            sampling_seed, requested_at
         ) VALUES (?1, 'pending', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            training_plan_id,
            generation_id,
            model.model_id,
            model.model_revision,
            model.model_sha256,
            model.quantization,
            prompt_version,
            reasoning_mode,
            sampling_seed,
            requested_at,
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

/**
 * Sets the runtime request ID for a pending training plan AI enhancement.
 * Returns `true` if the update was successful, `false` otherwise.
 */
pub(crate) fn set_training_plan_ai_runtime_request(
    conn: &Connection,
    training_plan_id: &str,
    generation_id: &str,
    runtime_request_id: &str,
    model: &ModelProvenance,
) -> Result<bool, String> {
    conn.execute(
        "UPDATE training_plan_ai_enhancements
         SET runtime_request_id = ?3, model_id = ?4, model_revision = ?5,
             model_sha256 = ?6, quantization = ?7
         WHERE training_plan_id = ?1 AND generation_id = ?2 AND status = 'pending'",
        params![
            training_plan_id,
            generation_id,
            runtime_request_id,
            model.model_id,
            model.model_revision,
            model.model_sha256,
            model.quantization,
        ],
    )
    .map(|updated| updated == 1)
    .map_err(|e| e.to_string())
}

/** Represents the completion details of a training plan AI enhancement. */
pub(crate) struct TrainingPlanAiCompletion<'a> {
    pub output: &'a TrainingPlanAiOutput,
    pub model: &'a ModelProvenance,
    pub prompt_version: &'a str,
    pub reasoning_mode: &'a str,
    pub sampling_seed: Option<u32>,
    pub completed_at: &'a str,
    pub latency_ms: u64,
    pub load_duration_ms: u64,
    pub generation_duration_ms: u64,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
}

/**
 * Saves the output and completion details of a training plan AI enhancement.
 * Returns `true` if the update was successful, `false` otherwise.
 */
pub(crate) fn complete_training_plan_ai_enhancement(
    conn: &Connection,
    training_plan_id: &str,
    generation_id: &str,
    completion: TrainingPlanAiCompletion<'_>,
) -> Result<bool, String> {
    let output_json = serde_json::to_string(completion.output).map_err(|e| e.to_string())?;
    let latency_ms = sql_i64(completion.latency_ms);
    let load_duration_ms = sql_i64(completion.load_duration_ms);
    let generation_duration_ms = sql_i64(completion.generation_duration_ms);
    conn.execute(
        "UPDATE training_plan_ai_enhancements
         SET status = 'completed', output_json = ?3, error_json = NULL,
             model_id = ?4, model_revision = ?5, model_sha256 = ?6, quantization = ?7,
             prompt_version = ?8, reasoning_mode = ?9, sampling_seed = ?10,
             completed_at = ?11, latency_ms = ?12, load_duration_ms = ?13,
             generation_duration_ms = ?14, prompt_tokens = ?15, completion_tokens = ?16
         WHERE training_plan_id = ?1 AND generation_id = ?2 AND status = 'pending'",
        params![
            training_plan_id,
            generation_id,
            output_json,
            completion.model.model_id,
            completion.model.model_revision,
            completion.model.model_sha256,
            completion.model.quantization,
            completion.prompt_version,
            completion.reasoning_mode,
            completion.sampling_seed,
            completion.completed_at,
            latency_ms,
            load_duration_ms,
            generation_duration_ms,
            completion.prompt_tokens,
            completion.completion_tokens,
        ],
    )
    .map(|updated| updated == 1)
    .map_err(|e| e.to_string())
}

/**
 * Saves the error details of a failed training plan AI enhancement.
 * Returns `true` if the update was successful, `false` otherwise.
 */
pub(crate) fn fail_training_plan_ai_enhancement(
    conn: &Connection,
    training_plan_id: &str,
    generation_id: &str,
    status: TrainingPlanAiStatus,
    error: &AiErrorDetails,
    completed_at: &str,
    latency_ms: Option<u64>,
) -> Result<bool, String> {
    if !matches!(
        status,
        TrainingPlanAiStatus::Failed | TrainingPlanAiStatus::NotAvailable
    ) {
        return Err("AI enhancement failures must use a failure status".to_string());
    }

    let error_json = serde_json::to_string(error).map_err(|e| e.to_string())?;
    let latency_ms = latency_ms.map(sql_i64);
    conn.execute(
        "UPDATE training_plan_ai_enhancements
         SET status = ?3, error_json = ?4, completed_at = ?5, latency_ms = ?6
         WHERE training_plan_id = ?1 AND generation_id = ?2 AND status = 'pending'",
        params![
            training_plan_id,
            generation_id,
            status.as_str(),
            error_json,
            completed_at,
            latency_ms,
        ],
    )
    .map(|updated| updated == 1)
    .map_err(|e| e.to_string())
}

/** Converts a `u64` value to `i64`, clamping to `i64::MAX` if necessary. */
fn sql_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/**
 * Cancels a pending training plan AI enhancement.
 * Returns the runtime request ID if it exists, or `None` otherwise.
*/
pub(crate) fn cancel_pending_training_plan_ai_enhancement(
    conn: &Connection,
    training_plan_id: &str,
    completed_at: &str,
) -> Result<Option<String>, String> {
    let runtime_request_id = conn
        .query_row(
            "SELECT runtime_request_id FROM training_plan_ai_enhancements
             WHERE training_plan_id = ?1 AND status = 'pending'",
            [training_plan_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .flatten();

    conn.execute(
        "UPDATE training_plan_ai_enhancements
         SET status = 'cancelled', completed_at = ?2
         WHERE training_plan_id = ?1 AND status = 'pending'",
        params![training_plan_id, completed_at],
    )
    .map_err(|e| e.to_string())?;

    Ok(runtime_request_id)
}

pub fn get_overall_feedbacks(
    state: &AppState,
    game_id: String,
    car_class: String,
    feedback_detail_level: FeedbackDetailLevel,
) -> Result<AnalysisFeedbackGroup, String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    validate_car_class(&conn, &game_id, &car_class)?;
    let sessions = get_recent_session_metrics(&conn, &game_id, Some(&car_class), None)?;

    Ok(aggregate_overall_feedback(&sessions, feedback_detail_level))
}

pub fn get_overall_scores(state: &AppState, game_id: String) -> Result<OverallScores, String> {
    let conn = state
        .db_connection
        .lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    // cutoff point is 7 days (1 week) ago
    let cutoff = (Utc::now() - Duration::days(7)).to_rfc3339();

    // calculate the overall scores for the current date and for the cutoff date as well
    let current_sessions = get_recent_session_metrics(&conn, &game_id, None, None)?;
    let previous_sessions = get_recent_session_metrics(&conn, &game_id, None, Some(&cutoff))?;
    let (current_skill_score, current_consistency_score) =
        calculate_profile_scores(&current_sessions);
    let (previous_skill_score, previous_consistency_score) =
        calculate_profile_scores(&previous_sessions);

    Ok(OverallScores {
        current_skill_score,
        previous_skill_score,
        current_consistency_score,
        previous_consistency_score,
    })
}

// returns an empty feedback group (no feedback)
fn empty_feedback_group() -> AnalysisFeedbackGroup {
    AnalysisFeedbackGroup {
        strengths: vec![],
        weaknesses: vec![],
        tips: vec![],
    }
}

// returns all available metrics for the most recent sessions
fn get_recent_session_metrics(
    conn: &Connection,
    game_id: &str,
    car_class: Option<&str>,
    ended_before: Option<&str>,
) -> Result<Vec<RecentSessionMetrics>, String> {
    let mut statement = conn
        .prepare("SELECT sessions.id, sessions.analysis_metrics
            FROM sessions
            INNER JOIN cars ON cars.id = sessions.car_id
            WHERE sessions.game_id = ?1 AND (?2 IS NULL OR cars.class = ?2) AND sessions.analysis_status = 'completed' AND (?3 IS NULL OR sessions.ended_at < ?3) ORDER BY sessions.ended_at DESC LIMIT ?4")
        .map_err(|e| e.to_string())?;

    // get the id and analysis metrics for every recent session
    let stored_sessions = statement
        .query_map(
            params![
                game_id,
                car_class,
                ended_before,
                OVERALL_FEEDBACK_SESSION_LIMIT as i64
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    // return the converted metrics
    stored_sessions
        .into_iter()
        .map(|(session_id, metrics_json)| {
            let metrics = serde_json::from_str(&metrics_json).map_err(|error| {
                format!("Invalid analysis metrics for session '{session_id}': {error}")
            })?;

            Ok(RecentSessionMetrics { metrics })
        })
        .collect()
}

/** Represents the context required for generating a training plan using AI. */
pub(crate) struct TrainingPlanAiContext {
    pub focus_metric_samples: Vec<AnalysisMetrics>,
    pub strengths: Vec<String>,
    pub weaknesses: Vec<String>,
}

/** Generates the AI context required for creating a training plan based on recent session metrics. */
pub(crate) fn get_training_plan_ai_context(
    conn: &Connection,
    game_id: &str,
    car_class: &str,
    focus_metric_id: &str,
) -> Result<TrainingPlanAiContext, String> {
    let sessions = get_recent_session_metrics(conn, game_id, Some(car_class), None)?;
    let metric_name = focus_metric_id.replace('_', " ");
    let focus_metric_samples = sessions
        .iter()
        .filter_map(|session| {
            session
                .metrics
                .iter()
                .find(|metric| metric.metrics_type == metric_name)
                .cloned()
        })
        .take(6)
        .collect();
    let feedback = aggregate_overall_feedback(&sessions, FeedbackDetailLevel::Balanced);

    Ok(TrainingPlanAiContext {
        focus_metric_samples,
        strengths: feedback
            .strengths
            .into_iter()
            .take(3)
            .map(|item| item.message)
            .collect(),
        weaknesses: feedback
            .weaknesses
            .into_iter()
            .take(3)
            .map(|item| item.message)
            .collect(),
    })
}

// returns the metrics that can be used as training plan options for the given game and car class
pub(crate) fn get_training_plan_option_metrics(
    conn: &Connection,
    game_id: &String,
    car_class: &str,
) -> Result<Vec<AggregatedMetric>, String> {
    validate_car_class(conn, game_id, car_class)?;
    let sessions = get_recent_session_metrics(conn, game_id, Some(car_class), None)?;

    // if there are not enough sessions to create training options then return an empty vector
    if sessions.len() < MINIMUM_SESSION_COUNT {
        return Ok(vec![]);
    }

    let metrics = aggregate_metrics(&sessions);

    let has_weakness = metrics
        .iter()
        .any(|metric| metric.score <= WEAKNESS_THRESHOLD);

    let has_mid_range_metric = metrics
        .iter()
        .any(|metric| metric.score > WEAKNESS_THRESHOLD && metric.score < STRENGTH_THRESHOLD);

    // filter the metrics based on the presence of weaknesses or mid-range metrics
    // if there are weaknesses then return up to 3 of the lowest-scoring weaknesses
    // if there are no weaknesses but there are mid-range metrics then return up to 3 of them
    // if there are only strengths then return the lowest-scoring strength
    let mut options: Vec<AggregatedMetric> = metrics
        .into_iter()
        .filter(|metric| {
            if has_weakness {
                metric.score <= WEAKNESS_THRESHOLD
            } else if has_mid_range_metric {
                metric.score > WEAKNESS_THRESHOLD && metric.score < STRENGTH_THRESHOLD
            } else {
                metric.score >= STRENGTH_THRESHOLD
            }
        })
        .collect();

    // sort by score ascending, then by name ascending
    options.sort_by(|left, right| {
        left.score
            .cmp(&right.score)
            .then_with(|| left.name.cmp(&right.name))
    });

    // return up to 3 weaknesses or mid-range metrics, otherwise only the lowest-scoring strength
    options.truncate(if has_weakness || has_mid_range_metric {
        3
    } else {
        1
    });

    Ok(options)
}

// returns the aggregated metric score for the given metric
pub(crate) fn get_aggregated_metric_score(
    conn: &Connection,
    game_id: &str,
    car_class: &str,
    metric_id: &str,
) -> Result<Option<i32>, String> {
    let sessions = get_recent_session_metrics(conn, game_id, Some(car_class), None)?;

    Ok(aggregate_metrics(&sessions)
        .into_iter()
        .find(|metric| metric.name.replace(' ', "_") == metric_id)
        .map(|metric| metric.score))
}

fn calculate_profile_scores(sessions: &[RecentSessionMetrics]) -> (Option<i32>, Option<i32>) {
    // if there is not enough sessions to create overall scores then return empty scores
    if sessions.len() < MINIMUM_SESSION_COUNT {
        return (None, None);
    }

    // get the aggregated metrics
    let metrics = aggregate_metrics(sessions);

    // calculate the skill score and consistency score using the confidence-weighted score
    // skill score is the base score + 15 times the confidence-weighted score of all metrics
    // consistency score is the confidence-weighted score of only the metrics that are considered consistency metrics
    let skill_percentage = confidence_weighted_score(metrics.iter());
    let skill_score = skill_percentage
        .map(|score| (BASE_OVERALL_SCORE + SKILL_SCORE_MULTIPLIER * score).round() as i32);
    let consistency_score = confidence_weighted_score(
        metrics
            .iter()
            .filter(|metric| CONSISTENCY_METRICS.contains(&metric.name.as_str())),
    )
    .map(|score| score.round() as i32);

    (skill_score, consistency_score)
}

// calculate and return the confidence-weighted score for a set of metrics
// `impl Iterator<Item = &'a AggregatedMetric>` means that the function accepts any iterator that yields references to AggregatedMetric,
// allowing for flexibility in how the metrics are provided (e.g., from a vector, slice, or other collection)
fn confidence_weighted_score<'a>(
    metrics: impl Iterator<Item = &'a AggregatedMetric>,
) -> Option<f64> {
    let (weighted_sum, weight_sum) = metrics.fold((0.0, 0.0), |totals, metric| {
        let confidence = f64::from(metric.confidence.clamp(0.0, 1.0));
        // accumulate the weighted score and the total weight
        (
            totals.0 + f64::from(metric.score) * confidence,
            totals.1 + confidence,
        )
    });

    if weight_sum > 0.0 {
        Some(weighted_sum / weight_sum)
    } else {
        None
    }
}

// create and return the overall feedback in a grouped structure
fn aggregate_overall_feedback(
    sessions: &[RecentSessionMetrics],
    feedback_detail_level: FeedbackDetailLevel,
) -> AnalysisFeedbackGroup {
    // if there is not enough sessions to create overall feedback then return empty feedback
    if sessions.len() < MINIMUM_SESSION_COUNT {
        return empty_feedback_group();
    }

    // get the aggregated metrics
    let metrics = aggregate_metrics(sessions);

    // filter strengths (score >= STRENGTH_THRESHOLD) and sort them by score descending, then by name ascending
    let mut strengths: Vec<&AggregatedMetric> = metrics
        .iter()
        .filter(|metric| metric.score >= STRENGTH_THRESHOLD)
        .collect();
    strengths.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.name.cmp(&right.name))
    });

    // filter weaknesses (score <= WEAKNESS_THRESHOLD) and sort them by score ascending, then by name ascending
    let mut weaknesses: Vec<&AggregatedMetric> = metrics
        .iter()
        .filter(|metric| metric.score <= WEAKNESS_THRESHOLD)
        .collect();
    weaknesses.sort_by(|left, right| {
        left.score
            .cmp(&right.score)
            .then_with(|| left.name.cmp(&right.name))
    });

    // filter improvable metrics (score < STRENGTH_THRESHOLD) and sort them by score ascending, then by name ascending
    let mut improvable: Vec<&AggregatedMetric> = metrics
        .iter()
        .filter(|metric| metric.score < STRENGTH_THRESHOLD)
        .collect();
    improvable.sort_by(|left, right| {
        left.score
            .cmp(&right.score)
            .then_with(|| left.name.cmp(&right.name))
    });

    let feedback_limit = match feedback_detail_level {
        FeedbackDetailLevel::Detailed => 5,
        FeedbackDetailLevel::Brief | FeedbackDetailLevel::Balanced => 3,
    };

    // take the highest-ranked feedbacks from every category and provide messages at the requested detail level
    AnalysisFeedbackGroup {
        strengths: strengths
            .into_iter()
            .take(feedback_limit)
            .map(|metric| {
                create_feedback_from_metric(
                    metric,
                    "strength",
                    create_strength_message(metric, feedback_detail_level),
                )
            })
            .collect(),
        weaknesses: weaknesses
            .into_iter()
            .take(feedback_limit)
            .map(|metric| {
                create_feedback_from_metric(
                    metric,
                    "weakness",
                    create_weakness_message(metric, feedback_detail_level),
                )
            })
            .collect(),
        tips: improvable
            .into_iter()
            .take(feedback_limit)
            .map(|metric| {
                create_feedback_from_metric(
                    metric,
                    "tip",
                    create_tip_message(metric, feedback_detail_level),
                )
            })
            .collect(),
    }
}

// return the aggregated metrics for the given sessions
fn aggregate_metrics(sessions: &[RecentSessionMetrics]) -> Vec<AggregatedMetric> {
    // create a map to accumulate the weighted scores, confidence, and recency weights for each metric
    let mut accumulators: HashMap<String, MetricAccumulator> = HashMap::new();

    // session_age is the index of the current session in the vector, where 0 is the most recent session
    for (session_age, session) in sessions.iter().enumerate() {
        let recency_weight = RECENCY_DECAY.powi(session_age as i32);
        let mut metrics_seen_in_session = HashSet::new();

        for metric in &session.metrics {
            // if the metric has already been seen in this session, skip it to avoid double-counting
            if !metrics_seen_in_session.insert(metric.metrics_type.clone()) {
                continue;
            }

            let confidence = f64::from(metric.confidence.clamp(0.0, 1.0));
            let score_weight = recency_weight * confidence;

            // create or update the accumulator for this metric type
            let accumulator = accumulators.entry(metric.metrics_type.clone()).or_default();
            accumulator.weighted_score_sum += f64::from(metric.value) * score_weight;
            accumulator.score_weight_sum += score_weight;
            accumulator.confidence_sum += confidence * recency_weight;
            accumulator.recency_weight_sum += recency_weight;
            accumulator.session_count += 1;
        }
    }

    accumulators
        .into_iter()
        .filter_map(|(name, accumulator)| {
            // if the metric does not meet the minimum session count or has no valid scores, skip it
            if accumulator.session_count < MINIMUM_SESSION_COUNT
                || accumulator.score_weight_sum <= 0.0
                || accumulator.recency_weight_sum <= 0.0
            {
                return None;
            }

            Some(AggregatedMetric {
                name,
                score: ((accumulator.weighted_score_sum / accumulator.score_weight_sum).round()
                    as i32)
                    .clamp(0, 100),
                confidence: (accumulator.confidence_sum / accumulator.recency_weight_sum) as f32,
                session_count: accumulator.session_count,
            })
        })
        .collect()
}

// create and return a feedback object based on the metric and the type of the feedback
fn create_feedback_from_metric(
    metric: &AggregatedMetric,
    feedback_type: &str,
    message: String,
) -> AnalysisFeedback {
    AnalysisFeedback {
        feedback_type: feedback_type.to_string(),
        message,
        corner: None,
        severity: match feedback_type {
            // if the score is lower than or equal to 40 then it is considered a high severity weakness
            "weakness" if metric.score <= 40 => Some("high".to_string()),
            "weakness" => Some("medium".to_string()),
            _ => Some("low".to_string()),
        },
        confidence: metric.confidence,
        estimated_time_loss: None,
        evidence: Some(format!(
            "Recency-weighted average across {} recent sessions.",
            metric.session_count
        )),
        supporting_lap_ids: vec![],
        track_position_start: None,
        track_position_end: None,
    }
}

// return a feedback message for a metric considered a strength
fn create_strength_message(
    metric: &AggregatedMetric,
    feedback_detail_level: FeedbackDetailLevel,
) -> String {
    let metric_name = display_metric_name(&metric.name);

    match feedback_detail_level {
        FeedbackDetailLevel::Brief => {
            format!("{metric_name}: recurring strength ({}/100).", metric.score)
        }
        FeedbackDetailLevel::Balanced => format!(
            "{} is a recurring strength, averaging {}/100 across {} recent sessions.",
            metric_name, metric.score, metric.session_count
        ),
        FeedbackDetailLevel::Detailed => format!(
            "{} is a well-established strength, with a recency-weighted average of {}/100 across {} recent sessions. {}",
            metric_name,
            metric.score,
            metric.session_count,
            create_coaching_action(&metric.name, true)
        ),
    }
}

// return a feedback message for a metric considered a weakness
fn create_weakness_message(
    metric: &AggregatedMetric,
    feedback_detail_level: FeedbackDetailLevel,
) -> String {
    let metric_name = display_metric_name(&metric.name);

    match feedback_detail_level {
        FeedbackDetailLevel::Brief => {
            format!("{metric_name}: recurring weakness ({}/100).", metric.score)
        }
        FeedbackDetailLevel::Balanced => format!(
            "{} is a recurring weakness, averaging {}/100 across {} recent sessions.",
            metric_name, metric.score, metric.session_count
        ),
        FeedbackDetailLevel::Detailed => format!(
            "{} remains a priority for improvement, with a recency-weighted average of {}/100 across {} recent sessions. {}",
            metric_name,
            metric.score,
            metric.session_count,
            create_coaching_action(&metric.name, false)
        ),
    }
}

// return a feedback message for a metric considered a tip
fn create_tip_message(
    metric: &AggregatedMetric,
    feedback_detail_level: FeedbackDetailLevel,
) -> String {
    match feedback_detail_level {
        FeedbackDetailLevel::Brief => create_brief_tip_message(&metric.name),
        FeedbackDetailLevel::Balanced => create_balanced_tip_message(&metric.name),
        FeedbackDetailLevel::Detailed => format!(
            "{} currently has a recency-weighted average of {}/100 across {} recent sessions, leaving clear room for improvement. {}",
            display_metric_name(&metric.name),
            metric.score,
            metric.session_count,
            create_coaching_action(&metric.name, false)
        ),
    }
}

fn create_brief_tip_message(metric_name: &str) -> String {
    match metric_name {
        "steering smoothness" => "Use smoother steering inputs.".to_string(),
        "throttle smoothness" => "Apply the throttle more progressively.".to_string(),
        "pace consistency" => "Focus on repeatable lap times.".to_string(),
        "braking consistency" => "Use consistent braking points.".to_string(),
        "racing line consistency" => "Use consistent turn-in, apex and exit points.".to_string(),
        _ => format!("Improve {metric_name}."),
    }
}

fn create_balanced_tip_message(metric_name: &str) -> String {
    match metric_name {
        "steering smoothness" => "Focus on making one smooth, deliberate steering input and reducing mid-corner corrections.".to_string(),
        "throttle smoothness" => "Apply the throttle progressively and avoid unnecessary lifts once acceleration begins.".to_string(),
        "pace consistency" => "Prioritize repeatable braking and corner exits before pushing for another fast lap.".to_string(),
        "braking consistency" => "Use stable trackside references and aim to begin braking at the same point each lap.".to_string(),
        "racing line consistency" => "Use repeatable turn-in, apex and exit references to reduce racing-line variation.".to_string(),
        _ => format!("Focus your next sessions on improving {metric_name}."),
    }
}

fn create_coaching_action(metric_name: &str, reinforce: bool) -> String {
    match (metric_name, reinforce) {
        ("steering smoothness", true) => "Preserve it by committing to one smooth turn-in input and minimizing mid-corner corrections.".to_string(),
        ("steering smoothness", false) => "Practice making one deliberate turn-in input and reducing mid-corner corrections.".to_string(),
        ("throttle smoothness", true) => "Reinforce it by applying the throttle progressively and avoiding unnecessary lifts once acceleration begins.".to_string(),
        ("throttle smoothness", false) => "Apply the throttle progressively and avoid unnecessary lifts once acceleration begins.".to_string(),
        ("pace consistency", true) => "Maintain it by using the same braking and corner-exit references before pushing for more pace.".to_string(),
        ("pace consistency", false) => "Prioritize repeatable braking and corner exits before pushing for another fast lap.".to_string(),
        ("braking consistency", true) => "Keep using stable trackside references so each braking phase begins at the same point.".to_string(),
        ("braking consistency", false) => "Choose stable trackside references and begin braking at the same point each lap.".to_string(),
        ("racing line consistency", true) => "Preserve it by repeating the same turn-in, apex and exit references each lap.".to_string(),
        ("racing line consistency", false) => "Use repeatable turn-in, apex and exit references to reduce racing-line variation.".to_string(),
        (_, true) => format!("Keep reinforcing {metric_name} through repeatable inputs and reference points."),
        (_, false) => format!("Focus your next sessions on improving {metric_name}."),
    }
}

// returns the metric name with the first letter capitalized for display purposes
fn display_metric_name(metric_name: &str) -> String {
    let mut characters = metric_name.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

// returns true if there is an active training plan for the given game and car class
pub(crate) fn is_active_plan_exists(
    conn: &Connection,
    game_id: &str,
    car_class: &str,
) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM training_plans
            WHERE game_id = ?1 AND car_class = ?2 AND status IN ('not started', 'in progress')
        )",
        params![game_id, car_class],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

// saves the generated training plan, its weeks and workouts into the database
pub(crate) fn save_generated_training_plan(
    conn: &Connection,
    training_plan: &TrainingPlan,
    weeks: &[TrainingWeek],
    workouts: &[Workout],
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO training_plans (
            id, user_id, game_id, car_class, focus_metric_id,
            focus_metric_baseline_score, focus_metric_final_score, is_result_seen,
            name, description, status, created_at, last_updated_at, started_at, ended_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            training_plan.id,
            training_plan.user_id,
            training_plan.game_id,
            training_plan.car_class,
            training_plan.focus_metric_id,
            training_plan.focus_metric_baseline_score,
            training_plan.focus_metric_final_score,
            training_plan.is_result_seen,
            training_plan.name,
            training_plan.description,
            training_plan.status,
            training_plan.created_at,
            training_plan.last_updated_at,
            training_plan.started_at,
            training_plan.ended_at,
        ],
    )
    .map_err(|error| error.to_string())?;

    for week in weeks {
        conn.execute(
            "INSERT INTO training_weeks (
                id, training_id, week_number, name, description, status,
                scheduled_start_date, scheduled_end_date, last_updated_at, started_at, ended_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                week.id,
                week.training_id,
                week.week_number,
                week.name,
                week.description,
                week.status,
                week.scheduled_start_date,
                week.scheduled_end_date,
                week.last_updated_at,
                week.started_at,
                week.ended_at,
            ],
        )
        .map_err(|error| error.to_string())?;
    }

    for workout in workouts {
        conn.execute(
            "INSERT INTO workouts (
                id, training_week_id, order_number, name, description, duration,
                layout_id, status, last_updated_at, started_at, ended_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                workout.id,
                workout.training_week_id,
                workout.order_number,
                workout.name,
                workout.description,
                workout.duration,
                workout.layout_id,
                workout.status,
                workout.last_updated_at,
                workout.started_at,
                workout.ended_at,
            ],
        )
        .map_err(|error| error.to_string())?;
    }

    Ok(())
}

// returns the status of the training plan with the given ID, or an error if it does not exist
pub(crate) fn get_training_plan_status(
    conn: &Connection,
    training_plan_id: &str,
) -> Result<String, String> {
    conn.query_row(
        "SELECT status FROM training_plans WHERE id = ?1",
        [training_plan_id],
        |row| row.get(0),
    )
    .map_err(|error| match error {
        rusqlite::Error::QueryReturnedNoRows => {
            format!("Training plan '{training_plan_id}' was not found")
        }
        _ => error.to_string(),
    })
}

// sets the status of the training plan and its weeks to 'cancelled' and updates the last_updated_at and ended_at timestamps
pub(crate) fn set_training_plan_cancelled(
    conn: &Connection,
    training_plan_id: &str,
    current_time: &str,
) -> Result<(), String> {
    conn.execute(
        "UPDATE training_plans
        SET status = 'cancelled', last_updated_at = ?2, ended_at = ?2
        WHERE id = ?1",
        params![training_plan_id, current_time],
    )
    .map_err(|error| error.to_string())?;

    conn.execute(
        "UPDATE training_weeks
        SET status = 'cancelled', last_updated_at = ?2, ended_at = ?2
        WHERE training_id = ?1 AND status IN ('not started', 'in progress')",
        params![training_plan_id, current_time],
    )
    .map_err(|error| error.to_string())?;

    Ok(())
}

// marks the result of a finished training plan as seen
pub(crate) fn set_training_plan_result_seen(
    conn: &Connection,
    training_plan_id: &str,
    current_time: &str,
) -> Result<(), String> {
    conn.execute(
        "UPDATE training_plans
        SET is_result_seen = 1, last_updated_at = ?2
        WHERE id = ?1 AND status = 'finished' AND is_result_seen = 0",
        params![training_plan_id, current_time],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

// returns the next pending workout for the given game, car, and session date if one exists
pub(crate) fn get_next_pending_workout(
    conn: &Connection,
    game_id: &str,
    car_id: &str,
    session_date: &str,
) -> Result<Option<PendingWorkout>, String> {
    conn.query_row(
        "SELECT training_plans.id, training_weeks.id, workouts.id,
                workouts.duration, workouts.layout_id, training_plans.car_class,
                training_plans.focus_metric_id
        FROM training_plans
        INNER JOIN cars ON cars.id = ?2 AND cars.class = training_plans.car_class
        INNER JOIN training_weeks ON training_weeks.training_id = training_plans.id
        INNER JOIN workouts ON workouts.training_week_id = training_weeks.id
        WHERE training_plans.game_id = ?1
          AND training_plans.status IN ('not started', 'in progress')
          AND training_weeks.status IN ('not started', 'in progress')
          AND training_weeks.scheduled_start_date <= ?3
          AND workouts.status = 'not started'
        ORDER BY training_weeks.week_number ASC, workouts.order_number ASC
        LIMIT 1",
        params![game_id, car_id, session_date],
        |row| {
            Ok(PendingWorkout {
                training_plan_id: row.get(0)?,
                training_week_id: row.get(1)?,
                workout_id: row.get(2)?,
                duration: row.get(3)?,
                layout_id: row.get(4)?,
                car_class: row.get(5)?,
                focus_metric_id: row.get(6)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

// updates the status of the workout, its training week, and its training plan as necessary
// returns true if the training plan was marked as finished, false otherwise
pub(crate) fn complete_workout_and_update_progress(
    conn: &Connection,
    workout: &PendingWorkout,
    workout_started_at: &str,
    current_time: &str,
) -> Result<bool, String> {
    // update the given workout
    let updated_workout_count = conn
        .execute(
            "UPDATE workouts
        SET status = 'finished', started_at = ?2, ended_at = ?3, last_updated_at = ?3
        WHERE id = ?1 AND training_week_id = ?4 AND status = 'not started'",
            params![
                workout.workout_id,
                workout_started_at,
                current_time,
                workout.training_week_id,
            ],
        )
        .map_err(|e| e.to_string())?;

    // if no row was updated, it means the workout was not available for completion
    if updated_workout_count != 1 {
        return Err(format!(
            "Could not update workout '{}': it is no longer available for completion",
            workout.workout_id
        ));
    }

    // update the training week associated with the completed workout
    let updated_week_count = conn
        .execute(
            "UPDATE training_weeks
        SET status = CASE WHEN status = 'not started' THEN 'in progress' ELSE status END,
            started_at = CASE WHEN status = 'not started' THEN ?2 ELSE started_at END,
            last_updated_at = ?2
        WHERE id = ?1 AND training_id = ?3 AND status IN ('not started', 'in progress')",
            params![
                workout.training_week_id,
                current_time,
                workout.training_plan_id
            ],
        )
        .map_err(|e| e.to_string())?;

    // if no row was updated, it means the training week was not available for progress update
    if updated_week_count != 1 {
        return Err(format!(
            "Could not update training week '{}': it is no longer active",
            workout.training_week_id
        ));
    }

    // update the training plan associated with the completed workout
    let updated_plan_count = conn
        .execute(
            "UPDATE training_plans
        SET status = CASE WHEN status = 'not started' THEN 'in progress' ELSE status END,
            started_at = CASE WHEN status = 'not started' THEN ?2 ELSE started_at END,
            last_updated_at = ?2
        WHERE id = ?1 AND status IN ('not started', 'in progress')",
            params![workout.training_plan_id, current_time],
        )
        .map_err(|e| e.to_string())?;

    // if no row was updated, it means the training plan was not available for progress update
    if updated_plan_count != 1 {
        return Err(format!(
            "Could not update training plan '{}': it is no longer active",
            workout.training_plan_id
        ));
    }

    // mark the training week as finished if all its workouts are finished
    conn.execute(
        "UPDATE training_weeks
        SET status = 'finished', ended_at = ?2, last_updated_at = ?2
        WHERE id = ?1 AND status = 'in progress'
            AND NOT EXISTS (
                SELECT 1 FROM workouts
                WHERE training_week_id = ?1 AND status != 'finished'
            )",
        params![workout.training_week_id, current_time],
    )
    .map_err(|e| e.to_string())?;

    // mark the training plan as finished if all its training weeks are finished
    let finished_plan_count = conn
        .execute(
            "UPDATE training_plans
        SET status = 'finished', ended_at = ?2, last_updated_at = ?2
        WHERE id = ?1 AND status = 'in progress'
            AND NOT EXISTS (
                SELECT 1 FROM training_weeks
                WHERE training_id = ?1 AND status != 'finished'
            )",
            params![workout.training_plan_id, current_time],
        )
        .map_err(|e| e.to_string())?;

    // return true if the training plan was marked as finished
    Ok(finished_plan_count == 1)
}

// gets the ID and focus metric ID of an unscored finished training plan, if one exists,
// and returns a tuple containing the two IDs: (id, focus_metric_id)
pub(crate) fn get_unscored_finished_plan(
    conn: &Connection,
    game_id: &str,
    car_class: &str,
    session_ended_at: &str,
) -> Result<Option<(String, String)>, String> {
    conn.query_row(
        "SELECT id, focus_metric_id
        FROM training_plans
        WHERE game_id = ?1 AND car_class = ?2 AND status = 'finished'
            AND focus_metric_final_score IS NULL AND ended_at >= ?3
        ORDER BY ended_at ASC
        LIMIT 1",
        params![game_id, car_class, session_ended_at],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(|e| e.to_string())
}

// sets the final score of a finished training plan if it hasn't been scored yet
// returns true if the score was set, false otherwise
pub(crate) fn set_training_plan_final_score(
    conn: &Connection,
    training_plan_id: &str,
    score: i32,
    current_time: &str,
) -> Result<bool, String> {
    conn.execute(
        "UPDATE training_plans
        SET focus_metric_final_score = ?2, last_updated_at = ?3
        WHERE id = ?1 AND status = 'finished' AND focus_metric_final_score IS NULL",
        params![training_plan_id, score, current_time],
    )
    .map(|updated| updated == 1)
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::sessions::save_session;
    use crate::query::test_support::{
        database_with_connection, make_session, make_training_plan, make_training_week,
        make_workout, state_with_connection,
    };
    use crate::structs::AnalysisMetrics;

    /** Creates a sample `ModelProvenance` instance. */
    fn test_model_provenance() -> ModelProvenance {
        ModelProvenance {
            model_id: "model-1".into(),
            model_revision: "revision-1".into(),
            model_sha256: "model-1-sha256".into(),
            quantization: "Q4_K_M".into(),
        }
    }

    /**
     * Creates an `AnalysisMetrics` instance with the specified parameters.
     *
     * # Arguments
     * * `name` - The name of the metric.
     * * `value` - The value of the metric.
     * * `confidence` - The confidence level of the metric.
     *
     * # Returns
     * An `AnalysisMetrics` instance with the specified name, value and confidence.
     */
    fn make_metric(name: &str, value: i32, confidence: f32) -> AnalysisMetrics {
        AnalysisMetrics {
            metrics_type: name.into(),
            value,
            raw_value: None,
            unit: None,
            confidence,
            sample_count: 10,
        }
    }

    /**
     * Creates a vector of `RecentSessionMetrics` instances based on the provided values.
     *
     * # Arguments
     * * `values` - A slice of tuples containing the name, value and confidence of each metric.
     *
     * # Returns
     * A vector of `RecentSessionMetrics` instances with the specified metrics.
     */
    fn recent_metrics(values: &[(&str, i32, f32)]) -> Vec<RecentSessionMetrics> {
        (0..3)
            .map(|_| RecentSessionMetrics {
                metrics: values
                    .iter()
                    .map(|(name, score, confidence)| make_metric(name, *score, *confidence))
                    .collect(),
            })
            .collect()
    }

    /**
     * Saves multiple sessions with the specified analysis metrics.
     *
     * # Arguments
     * * `connection` - The database connection to use for saving the sessions.
     * * `values` - A slice of tuples containing the name, value and confidence of each metric.
     */
    fn save_sessions_with_metrics(connection: &mut Connection, values: &[(&str, i32, f32)]) {
        for index in 0..3 {
            let mut stored = make_session(
                &format!("session-{index}"),
                &format!("2026-01-0{}", index + 1),
            );
            stored.analysis_metrics = values
                .iter()
                .map(|(name, score, confidence)| make_metric(name, *score, *confidence))
                .collect();

            save_session(connection, stored).unwrap();
        }
    }

    #[test]
    fn training_lists_return_saved_rows_and_report_missing_tables() {
        let connection = database_with_connection();

        let training_plan = make_training_plan("plan-1");
        let training_week = make_training_week("week-1", "plan-1");
        let training_workout = make_workout("workout-1", "week-1");

        save_generated_training_plan(
            &connection,
            &training_plan,
            &[training_week],
            &[training_workout],
        )
        .unwrap();
        connection
            .execute_batch(
                "INSERT INTO daily_challenges VALUES
            ('challenge-1', 'Pace challenge', 'Complete laps', 'laps', 'layout-1', 10, 3, NULL);",
            )
            .unwrap();

        let app_state = state_with_connection(connection);

        let plans = get_all_training_plans(&app_state).unwrap();
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].id, "plan-1");
        assert_eq!(plans[0].car_class, "GT3");

        let weeks = get_all_training_weeks(&app_state).unwrap();
        assert_eq!(weeks.len(), 1);
        assert_eq!(weeks[0].training_id, "plan-1");

        let workouts = get_all_workouts(&app_state).unwrap();
        assert_eq!(workouts.len(), 1);
        assert_eq!(workouts[0].duration, 20);

        let challenges = get_all_daily_challenges(&app_state).unwrap();
        assert_eq!(challenges.len(), 1);
        assert_eq!(challenges[0].challenge_type, "laps");
        assert_eq!(challenges[0].current_value, 3);

        let missing = state_with_connection(Connection::open_in_memory().unwrap());
        assert!(get_all_training_plans(&missing).is_err());
        assert!(get_all_training_weeks(&missing).is_err());
        assert!(get_all_workouts(&missing).is_err());
        assert!(get_all_daily_challenges(&missing).is_err());
    }

    #[test]
    fn training_plan_ai_records_round_trip_and_reject_malformed_json() {
        let connection = database_with_connection();
        let plan = make_training_plan("plan-ai");
        let model = test_model_provenance();

        save_generated_training_plan(&connection, &plan, &[], &[]).unwrap();
        save_pending_training_plan_ai_enhancement(
            &connection,
            "plan-ai",
            "generation-1",
            &model,
            "training_plan.v1",
            "non_thinking",
            None,
            "2026-01-01T00:00:00Z",
        )
        .unwrap();

        let state = state_with_connection(connection);
        let pending = get_training_plan_ai_enhancement(&state, "plan-ai".into())
            .unwrap()
            .unwrap();
        assert_eq!(pending.status, TrainingPlanAiStatus::Pending);
        assert_eq!(
            get_all_training_plan_ai_enhancements(&state).unwrap().len(),
            1
        );
        assert!(get_training_plan_ai_enhancement(&state, "missing".into())
            .unwrap()
            .is_none());

        let stale_output = TrainingPlanAiOutput {
            plan_name: "Stale".into(),
            plan_description: "Must not be stored".into(),
            weeks: vec![],
        };
        assert!(!complete_training_plan_ai_enhancement(
            &state.db_connection.lock().unwrap(),
            "plan-ai",
            "stale-generation",
            TrainingPlanAiCompletion {
                output: &stale_output,
                model: &model,
                prompt_version: "training_plan.v1",
                reasoning_mode: "non_thinking",
                sampling_seed: None,
                completed_at: "2026-01-01T00:00:01Z",
                latency_ms: 1,
                load_duration_ms: 0,
                generation_duration_ms: 1,
                prompt_tokens: 1,
                completion_tokens: 1,
            },
        )
        .unwrap());
        assert_eq!(
            get_training_plan_ai_enhancement(&state, "plan-ai".into())
                .unwrap()
                .unwrap()
                .status,
            TrainingPlanAiStatus::Pending
        );

        state
            .db_connection
            .lock()
            .unwrap()
            .execute(
                "UPDATE training_plan_ai_enhancements
                 SET status = 'completed', output_json = 'not-json'
                 WHERE training_plan_id = 'plan-ai'",
                [],
            )
            .unwrap();
        assert!(get_training_plan_ai_enhancement(&state, "plan-ai".into())
            .unwrap_err()
            .contains("column 2"));
    }

    #[test]
    fn recent_metrics_and_overall_outputs_filter_sessions() {
        let mut connection = database_with_connection();
        save_sessions_with_metrics(
            &mut connection,
            &[
                ("pace consistency", 45, 0.9),
                ("steering smoothness", 85, 0.8),
                ("throttle smoothness", 70, 0.7),
            ],
        );

        let mut excluded = make_session("excluded", "2026-01-04");
        excluded.car_id = "car-2".into();
        excluded.analysis_metrics = vec![make_metric("pace consistency", 100, 1.0)];
        save_session(&mut connection, excluded).unwrap();

        let all = get_recent_session_metrics(&connection, "game-1", None, None).unwrap();
        assert_eq!(all.len(), 4);

        let gt3 = get_recent_session_metrics(&connection, "game-1", Some("GT3"), None).unwrap();
        assert_eq!(gt3.len(), 3);

        let before =
            get_recent_session_metrics(&connection, "game-1", Some("GT3"), Some("2026-01-03"))
                .unwrap();
        assert_eq!(before.len(), 2);
        assert!(
            get_recent_session_metrics(&connection, "other-game", None, None)
                .unwrap()
                .is_empty()
        );

        let options =
            get_training_plan_option_metrics(&connection, &"game-1".into(), "GT3").unwrap();
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].name, "pace consistency");
        assert_eq!(
            get_aggregated_metric_score(&connection, "game-1", "GT3", "pace_consistency").unwrap(),
            Some(45)
        );
        assert_eq!(
            get_aggregated_metric_score(&connection, "game-1", "GT3", "unknown").unwrap(),
            None
        );

        let state = state_with_connection(connection);

        let brief = get_overall_feedbacks(
            &state,
            "game-1".into(),
            "GT3".into(),
            FeedbackDetailLevel::Brief,
        )
        .unwrap();
        assert_eq!(brief.strengths.len(), 1);
        assert_eq!(brief.weaknesses.len(), 1);
        assert_eq!(brief.tips.len(), 2);

        let detailed = get_overall_feedbacks(
            &state,
            "game-1".into(),
            "GT3".into(),
            FeedbackDetailLevel::Detailed,
        )
        .unwrap();
        assert!(detailed.strengths[0].message.contains("well-established"));

        let scores = get_overall_scores(&state, "game-1".into()).unwrap();
        assert!(scores.current_skill_score.is_some());
        assert!(scores.current_consistency_score.is_some());
        assert!(scores.previous_skill_score.is_some());
        assert!(get_overall_feedbacks(
            &state,
            "game-1".into(),
            "unsupported".into(),
            FeedbackDetailLevel::Brief
        )
        .is_err());
    }

    #[test]
    fn metric_queries_handle_insufficient_sessions_invalid_json_and_bad_schema() {
        let mut connection = database_with_connection();
        save_session(&mut connection, make_session("few", "2026-01-02")).unwrap();

        assert!(
            get_training_plan_option_metrics(&connection, &"game-1".into(), "GT3")
                .unwrap()
                .is_empty()
        );
        assert!(get_overall_feedbacks(
            &state_with_connection(database_with_connection()),
            "game-1".into(),
            "GT3".into(),
            FeedbackDetailLevel::Brief
        )
        .unwrap()
        .tips
        .is_empty());

        connection
            .execute(
                "UPDATE sessions SET analysis_metrics = 'invalid' WHERE id = 'few'",
                [],
            )
            .unwrap();
        assert!(
            get_recent_session_metrics(&connection, "game-1", None, None)
                .unwrap_err()
                .contains("few")
        );

        let state = state_with_connection(Connection::open_in_memory().unwrap());
        assert!(get_overall_scores(&state, "game-1".into()).is_err());
        assert!(get_training_plan_option_metrics(
            &Connection::open_in_memory().unwrap(),
            &"game-1".into(),
            "GT3"
        )
        .is_err());
        assert!(get_aggregated_metric_score(
            &Connection::open_in_memory().unwrap(),
            "game-1",
            "GT3",
            "pace_consistency"
        )
        .is_err());
    }

    #[test]
    fn aggregation_covers_weakness_midrange_and_strength_options() {
        for (score, expected) in [(55, 55), (70, 70), (90, 90)] {
            let mut connection = database_with_connection();
            save_sessions_with_metrics(&mut connection, &[("pace consistency", score, 1.0)]);

            let options =
                get_training_plan_option_metrics(&connection, &"game-1".into(), "GT3").unwrap();
            assert_eq!(options.len(), 1);
            assert_eq!(options[0].score, expected);
        }

        let sessions = recent_metrics(&[
            ("pace consistency", 30, 1.0),
            ("steering smoothness", 95, 1.0),
        ]);

        let all = aggregate_metrics(&sessions);
        assert_eq!(all.len(), 2);
        assert_eq!(calculate_profile_scores(&sessions).1, Some(30));
        assert!(calculate_profile_scores(&[]).0.is_none());
        assert_eq!(
            confidence_weighted_score(all.iter().filter(|metric| metric.score == 30)),
            Some(30.0)
        );
        assert_eq!(
            confidence_weighted_score(
                [AggregatedMetric {
                    name: "no-confidence".into(),
                    score: 50,
                    confidence: 0.0,
                    session_count: 3,
                }]
                .iter()
            ),
            None
        );

        let balanced = aggregate_overall_feedback(&sessions, FeedbackDetailLevel::Balanced);
        assert_eq!(balanced.strengths.len(), 1);
        assert_eq!(balanced.weaknesses.len(), 1);
        assert_eq!(balanced.weaknesses[0].severity.as_deref(), Some("high"));
        assert!(aggregate_overall_feedback(&[], FeedbackDetailLevel::Brief)
            .tips
            .is_empty());

        let duplicate = RecentSessionMetrics {
            metrics: vec![
                make_metric("duplicate", 10, 1.0),
                make_metric("duplicate", 100, 1.0),
            ],
        };
        let repeated = vec![
            duplicate,
            RecentSessionMetrics {
                metrics: vec![make_metric("duplicate", 10, 1.0)],
            },
            RecentSessionMetrics {
                metrics: vec![make_metric("duplicate", 10, 1.0)],
            },
        ];

        assert_eq!(aggregate_metrics(&repeated)[0].score, 10);
        assert!(aggregate_metrics(&recent_metrics(&[("zero", 80, 0.0)])).is_empty());
        assert!(aggregate_metrics(&[RecentSessionMetrics {
            metrics: vec![make_metric("rare", 50, 1.0)]
        }])
        .is_empty());
    }

    #[test]
    fn feedback_messages_cover_all_detail_levels_and_coaching_variants() {
        for name in [
            "steering smoothness",
            "throttle smoothness",
            "pace consistency",
            "braking consistency",
            "racing line consistency",
            "other metric",
        ] {
            assert!(!create_brief_tip_message(name).is_empty());
            assert!(!create_balanced_tip_message(name).is_empty());
            assert!(!create_coaching_action(name, true).is_empty());
            assert!(!create_coaching_action(name, false).is_empty());
        }

        let strong = AggregatedMetric {
            name: "pace consistency".into(),
            score: 88,
            confidence: 0.9,
            session_count: 3,
        };
        let weak = AggregatedMetric {
            name: "pace consistency".into(),
            score: 55,
            confidence: 0.9,
            session_count: 3,
        };

        for level in [
            FeedbackDetailLevel::Brief,
            FeedbackDetailLevel::Balanced,
            FeedbackDetailLevel::Detailed,
        ] {
            assert!(!create_strength_message(&strong, level).is_empty());
            assert!(!create_weakness_message(&weak, level).is_empty());
            assert!(!create_tip_message(&weak, level).is_empty());
        }

        assert_eq!(
            create_feedback_from_metric(&weak, "weakness", "Improve".into())
                .severity
                .as_deref(),
            Some("medium")
        );
        assert_eq!(
            create_feedback_from_metric(&strong, "strength", "Good".into())
                .severity
                .as_deref(),
            Some("low")
        );
        assert_eq!(display_metric_name("pace consistency"), "Pace consistency");
        assert_eq!(display_metric_name(""), "");
    }

    #[test]
    fn plan_lifecycle_finishes_workout_and_records_final_score() {
        let connection = database_with_connection();
        let training_plan = make_training_plan("plan-1");
        let training_week = make_training_week("week-1", "plan-1");
        let training_workout = make_workout("workout-1", "week-1");

        save_generated_training_plan(
            &connection,
            &training_plan,
            &[training_week],
            &[training_workout],
        )
        .unwrap();

        assert!(is_active_plan_exists(&connection, "game-1", "GT3").unwrap());
        assert!(!is_active_plan_exists(&connection, "game-1", "GT4").unwrap());
        assert_eq!(
            get_training_plan_status(&connection, "plan-1").unwrap(),
            "not started"
        );
        assert_eq!(
            get_training_plan_status(&connection, "missing").unwrap_err(),
            "Training plan 'missing' was not found"
        );
        assert!(
            get_next_pending_workout(&connection, "game-1", "car-1", "2026-01-02")
                .unwrap()
                .is_some()
        );
        assert!(
            get_next_pending_workout(&connection, "game-1", "car-2", "2026-01-02")
                .unwrap()
                .is_none()
        );

        let pending = get_next_pending_workout(&connection, "game-1", "car-1", "2026-01-02")
            .unwrap()
            .unwrap();
        assert_eq!(pending.workout_id, "workout-1");
        assert_eq!(pending.duration, 20);
        assert!(complete_workout_and_update_progress(
            &connection,
            &pending,
            "2026-01-02",
            "2026-01-03"
        )
        .unwrap());
        assert!(complete_workout_and_update_progress(
            &connection,
            &pending,
            "2026-01-02",
            "2026-01-03"
        )
        .is_err());
        assert_eq!(
            get_training_plan_status(&connection, "plan-1").unwrap(),
            "finished"
        );
        assert!(!is_active_plan_exists(&connection, "game-1", "GT3").unwrap());
        assert_eq!(
            get_unscored_finished_plan(&connection, "game-1", "GT3", "2026-01-02").unwrap(),
            Some(("plan-1".into(), "pace_consistency".into()))
        );
        assert!(
            get_unscored_finished_plan(&connection, "game-1", "GT3", "2026-01-04")
                .unwrap()
                .is_none()
        );
        assert!(set_training_plan_final_score(&connection, "plan-1", 77, "2026-01-04").unwrap());
        assert!(!set_training_plan_final_score(&connection, "plan-1", 80, "2026-01-05").unwrap());
        assert!(
            get_unscored_finished_plan(&connection, "game-1", "GT3", "2026-01-02")
                .unwrap()
                .is_none()
        );

        set_training_plan_result_seen(&connection, "plan-1", "2026-01-05").unwrap();
        assert!(
            get_all_training_plans(&state_with_connection(connection)).unwrap()[0].is_result_seen
        );
    }

    #[test]
    fn plan_progress_can_leave_another_week_pending_and_cancel_active_weeks() {
        let connection = database_with_connection();
        let training_plan = make_training_plan("plan-1");
        let first_week = make_training_week("week-1", "plan-1");
        let mut second_week = make_training_week("week-2", "plan-1");
        second_week.week_number = 2;
        second_week.scheduled_start_date = "2026-01-08".into();

        save_generated_training_plan(
            &connection,
            &training_plan,
            &[first_week, second_week],
            &[
                make_workout("workout-1", "week-1"),
                make_workout("workout-2", "week-2"),
            ],
        )
        .unwrap();

        let pending = get_next_pending_workout(&connection, "game-1", "car-1", "2026-01-02")
            .unwrap()
            .unwrap();
        assert!(!complete_workout_and_update_progress(
            &connection,
            &pending,
            "2026-01-02",
            "2026-01-03"
        )
        .unwrap());

        set_training_plan_cancelled(&connection, "plan-1", "2026-01-04").unwrap();
        assert_eq!(
            get_training_plan_status(&connection, "plan-1").unwrap(),
            "cancelled"
        );
        assert!(
            get_next_pending_workout(&connection, "game-1", "car-1", "2026-01-10")
                .unwrap()
                .is_none()
        );

        let weeks = get_all_training_weeks(&state_with_connection(connection)).unwrap();
        assert_eq!(
            weeks
                .iter()
                .find(|week| week.id == "week-2")
                .unwrap()
                .status,
            "cancelled"
        );
    }

    #[test]
    fn plan_queries_report_missing_tables_and_duplicate_inserts() {
        let connection = database_with_connection();
        let training_plan = make_training_plan("plan-1");

        save_generated_training_plan(&connection, &training_plan, &[], &[]).unwrap();

        assert!(save_generated_training_plan(&connection, &training_plan, &[], &[]).is_err());

        let missing = Connection::open_in_memory().unwrap();
        assert!(is_active_plan_exists(&missing, "game-1", "GT3").is_err());
        assert!(get_training_plan_status(&missing, "plan-1").is_err());
        assert!(set_training_plan_cancelled(&missing, "plan-1", "now").is_err());
        assert!(set_training_plan_result_seen(&missing, "plan-1", "now").is_err());
        assert!(get_next_pending_workout(&missing, "game-1", "car-1", "now").is_err());
        assert!(get_unscored_finished_plan(&missing, "game-1", "GT3", "now").is_err());
        assert!(set_training_plan_final_score(&missing, "plan-1", 50, "now").is_err());
        assert!(save_generated_training_plan(&missing, &training_plan, &[], &[]).is_err());
    }

    #[test]
    fn training_options_rank_and_limit_multiple_candidates() {
        let mut connection = database_with_connection();
        save_sessions_with_metrics(
            &mut connection,
            &[
                ("braking consistency", 59, 1.0),
                ("pace consistency", 40, 1.0),
                ("steering smoothness", 50, 1.0),
                ("throttle smoothness", 55, 1.0),
                ("racing line consistency", 70, 1.0),
            ],
        );

        let options =
            get_training_plan_option_metrics(&connection, &"game-1".into(), "GT3").unwrap();
        assert_eq!(
            options
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            [
                "pace consistency",
                "steering smoothness",
                "throttle smoothness"
            ]
        );

        let mut connection = database_with_connection();
        save_sessions_with_metrics(
            &mut connection,
            &[
                ("pace consistency", 65, 1.0),
                ("braking consistency", 66, 1.0),
                ("steering smoothness", 67, 1.0),
                ("throttle smoothness", 68, 1.0),
                ("racing line consistency", 90, 1.0),
            ],
        );

        let options =
            get_training_plan_option_metrics(&connection, &"game-1".into(), "GT3").unwrap();
        assert_eq!(options.len(), 3);
        assert_eq!(options[0].name, "pace consistency");
        assert_eq!(options[2].name, "steering smoothness");

        assert!(
            get_training_plan_option_metrics(&connection, &"game-1".into(), "invalid-class")
                .is_err()
        );
    }

    #[test]
    fn aggregation_clamps_scores_confidence_and_excludes_sparse_metrics() {
        let sessions = recent_metrics(&[("too high", 150, 2.0), ("too low", -20, -1.0)]);
        let metrics = aggregate_metrics(&sessions);

        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0].name, "too high");
        assert_eq!(metrics[0].score, 100);
        assert_eq!(metrics[0].confidence, 1.0);
        assert_eq!(confidence_weighted_score(metrics.iter()), Some(100.0));

        let mix = [
            AggregatedMetric {
                name: "a".into(),
                score: 20,
                confidence: 2.0,
                session_count: 3,
            },
            AggregatedMetric {
                name: "b".into(),
                score: 80,
                confidence: -1.0,
                session_count: 3,
            },
        ];
        assert_eq!(confidence_weighted_score(mix.iter()), Some(20.0));
        assert!(
            calculate_profile_scores(&recent_metrics(&[("zero", 50, 0.0)]))
                .0
                .is_none()
        );
    }

    #[test]
    fn training_list_and_metric_queries_reject_invalid_row_types() {
        for (table, list_query) in [
            ("training_plans", 0),
            ("training_weeks", 1),
            ("workouts", 2),
            ("daily_challenges", 3),
        ] {
            let connection = database_with_connection();
            match table {
                "training_plans" => connection.execute_batch("INSERT INTO training_plans
                    (id, game_id, car_class, focus_metric_id, is_result_seen, name, status, created_at)
                    VALUES (NULL, 'game-1', 'GT3', 'pace', 0, 'Plan', 'not started', 'now');").unwrap(),
                "training_weeks" => connection.execute_batch("INSERT INTO training_weeks
                    (id, training_id, week_number, name, status, scheduled_start_date, scheduled_end_date)
                    VALUES (NULL, 'plan-1', 1, 'Week', 'not started', 'now', 'later');").unwrap(),
                "workouts" => connection.execute_batch("INSERT INTO workouts
                    (id, training_week_id, order_number, name, duration, status)
                    VALUES (NULL, 'week-1', 1, 'Work', 20, 'not started');").unwrap(),
                _ => connection.execute_batch("INSERT INTO daily_challenges
                    (id, name, description, type, target_value, current_value)
                    VALUES (NULL, 'Challenge', 'Do laps', 'laps', 10, 0);").unwrap(),
            }

            let app_state = state_with_connection(connection);
            assert!(match list_query {
                0 => get_all_training_plans(&app_state).is_err(),
                1 => get_all_training_weeks(&app_state).is_err(),
                2 => get_all_workouts(&app_state).is_err(),
                _ => get_all_daily_challenges(&app_state).is_err(),
            });
        }

        let mut connection = database_with_connection();
        save_session(&mut connection, make_session("bad", "2026-01-02")).unwrap();
        connection
            .execute_batch("UPDATE sessions SET id = NULL WHERE id = 'bad';")
            .unwrap();

        assert!(get_recent_session_metrics(&connection, "game-1", None, None).is_err());
    }

    #[test]
    fn completion_reports_each_unavailable_progress_stage() {
        let make_pending = || {
            let connection = database_with_connection();
            save_generated_training_plan(
                &connection,
                &make_training_plan("plan-1"),
                &[make_training_week("week-1", "plan-1")],
                &[make_workout("workout-1", "week-1")],
            )
            .unwrap();
            let pending = get_next_pending_workout(&connection, "game-1", "car-1", "2026-01-02")
                .unwrap()
                .unwrap();

            (connection, pending)
        };

        let (connection, pending) = make_pending();
        connection
            .execute_batch("UPDATE workouts SET status = 'finished';")
            .unwrap();
        assert!(
            complete_workout_and_update_progress(&connection, &pending, "start", "end")
                .unwrap_err()
                .contains("no longer available")
        );

        let (connection, pending) = make_pending();
        connection
            .execute_batch("UPDATE training_weeks SET status = 'cancelled';")
            .unwrap();
        assert!(
            complete_workout_and_update_progress(&connection, &pending, "start", "end")
                .unwrap_err()
                .contains("no longer active")
        );

        let (connection, pending) = make_pending();
        connection
            .execute_batch("UPDATE training_plans SET status = 'cancelled';")
            .unwrap();
        assert!(
            complete_workout_and_update_progress(&connection, &pending, "start", "end")
                .unwrap_err()
                .contains("no longer active")
        );

        let (connection, pending) = make_pending();
        connection.execute_batch("DROP TABLE workouts;").unwrap();
        assert!(
            complete_workout_and_update_progress(&connection, &pending, "start", "end").is_err()
        );
    }

    #[test]
    fn generated_plan_save_reports_week_and_workout_insert_errors() {
        let connection = database_with_connection();
        let duplicated_week = make_training_week("week-1", "plan-1");
        assert!(save_generated_training_plan(
            &connection,
            &make_training_plan("plan-1"),
            &[duplicated_week.clone(), duplicated_week],
            &[]
        )
        .is_err());

        let connection = database_with_connection();
        let duplicated_workout = make_workout("workout-1", "week-1");
        assert!(save_generated_training_plan(
            &connection,
            &make_training_plan("plan-1"),
            &[make_training_week("week-1", "plan-1")],
            &[duplicated_workout.clone(), duplicated_workout]
        )
        .is_err());
    }

    #[test]
    fn overall_outputs_handle_empty_data_and_poisoned_database_locks() {
        let app_state = state_with_connection(database_with_connection());

        let scores = get_overall_scores(&app_state, "game-1".into()).unwrap();
        assert_eq!(scores.current_skill_score, None);
        assert_eq!(scores.previous_skill_score, None);
        assert_eq!(scores.current_consistency_score, None);
        assert_eq!(scores.previous_consistency_score, None);

        let feedback = get_overall_feedbacks(
            &app_state,
            "game-1".into(),
            "GT3".into(),
            FeedbackDetailLevel::Balanced,
        )
        .unwrap();
        assert!(feedback.strengths.is_empty());
        assert!(feedback.weaknesses.is_empty());
        assert!(feedback.tips.is_empty());

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = app_state.db_connection.lock().unwrap();
            panic!("poison database lock for training query tests");
        }));

        assert_eq!(
            get_overall_scores(&app_state, "game-1".into()).unwrap_err(),
            "Database lock was poisoned"
        );
        assert_eq!(
            get_overall_feedbacks(
                &app_state,
                "game-1".into(),
                "GT3".into(),
                FeedbackDetailLevel::Brief
            )
            .unwrap_err(),
            "Database lock was poisoned"
        );
    }
}
