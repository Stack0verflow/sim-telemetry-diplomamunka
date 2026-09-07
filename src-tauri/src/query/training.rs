use rusqlite::{params, Connection, OptionalExtension};
use tauri::State;
use std::collections::{HashMap, HashSet};
use chrono::{Duration, Utc};

use crate::structs;
use structs::{
    AnalysisFeedback, AnalysisFeedbackGroup, AppState,
    RecentSessionMetrics, AggregatedMetric, MetricAccumulator, OverallScores,
    DailyChallenge, TrainingPlan, TrainingWeek, Workout, PendingWorkout
};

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

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FeedbackDetailLevel {
    Brief,
    Balanced,
    Detailed,
}

#[tauri::command]
pub fn get_all_training_plans(state: State<'_, AppState>) -> Result<Vec<TrainingPlan>, String> {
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

#[tauri::command]
pub fn get_all_training_weeks(state: State<'_, AppState>) -> Result<Vec<TrainingWeek>, String> {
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

#[tauri::command]
pub fn get_all_workouts(state: State<'_, AppState>) -> Result<Vec<Workout>, String> {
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

#[tauri::command]
pub fn get_all_daily_challenges(state: State<'_, AppState>) -> Result<Vec<DailyChallenge>, String> {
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

#[tauri::command]
pub fn get_overall_feedbacks(state: State<'_, AppState>, game_id: String, car_class: String, feedback_detail_level: FeedbackDetailLevel) -> Result<AnalysisFeedbackGroup, String> {
    let conn = state.db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;
    validate_car_class(&conn, &game_id, &car_class)?;
    let sessions = get_recent_session_metrics(&conn, &game_id, Some(&car_class), None)?;

    Ok(aggregate_overall_feedback(&sessions, feedback_detail_level))
}

#[tauri::command]
pub fn get_overall_scores(state: State<'_, AppState>, game_id: String) -> Result<OverallScores, String> {
    let conn = state.db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    // cutoff point is 7 days (1 week) ago
    let cutoff = (Utc::now() - Duration::days(7)).to_rfc3339();

    // calculate the overall scores for the current date and for the cutoff date as well
    let current_sessions = get_recent_session_metrics(&conn, &game_id, None, None)?;
    let previous_sessions = get_recent_session_metrics(&conn, &game_id, None, Some(&cutoff))?;
    let (current_skill_score, current_consistency_score) = calculate_profile_scores(&current_sessions);
    let (previous_skill_score, previous_consistency_score) = calculate_profile_scores(&previous_sessions);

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
fn get_recent_session_metrics(conn: &Connection, game_id: &str, car_class: Option<&str>, ended_before: Option<&str>) -> Result<Vec<RecentSessionMetrics>, String> {
    let mut statement = conn
        .prepare("SELECT sessions.id, sessions.analysis_metrics
            FROM sessions
            INNER JOIN cars ON cars.id = sessions.car_id
            WHERE sessions.game_id = ?1 AND (?2 IS NULL OR cars.class = ?2) AND sessions.analysis_status = 'completed' AND (?3 IS NULL OR sessions.ended_at < ?3) ORDER BY sessions.ended_at DESC LIMIT ?4")
        .map_err(|e| e.to_string())?;

    // get the id and analysis metrics for every recent session
    let stored_sessions = statement
        .query_map(params![game_id, car_class, ended_before, OVERALL_FEEDBACK_SESSION_LIMIT as i64], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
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

// returns the metrics that can be used as training plan options for the given game and car class
pub(crate) fn get_training_plan_option_metrics(conn: &Connection, game_id: &String, car_class: &str) -> Result<Vec<AggregatedMetric>, String> {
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
        .any(|metric| {
            metric.score > WEAKNESS_THRESHOLD && metric.score < STRENGTH_THRESHOLD
        });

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
                metric.score > WEAKNESS_THRESHOLD
                    && metric.score < STRENGTH_THRESHOLD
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
    options.truncate(if has_weakness || has_mid_range_metric { 3 } else { 1 });

    Ok(options)
}

// returns the aggregated metric score for the given metric
pub(crate) fn get_aggregated_metric_score(conn: &Connection, game_id: &str, car_class: &str, metric_id: &str) -> Result<Option<i32>, String> {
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
    let skill_score = skill_percentage.map(|score| (BASE_OVERALL_SCORE + SKILL_SCORE_MULTIPLIER * score).round() as i32);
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
fn confidence_weighted_score<'a>(metrics: impl Iterator<Item = &'a AggregatedMetric>) -> Option<f64> {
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
fn aggregate_overall_feedback(sessions: &[RecentSessionMetrics], feedback_detail_level: FeedbackDetailLevel) -> AnalysisFeedbackGroup {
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
fn create_feedback_from_metric(metric: &AggregatedMetric, feedback_type: &str, message: String) -> AnalysisFeedback {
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
fn create_strength_message(metric: &AggregatedMetric, feedback_detail_level: FeedbackDetailLevel) -> String {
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
fn create_weakness_message(metric: &AggregatedMetric, feedback_detail_level: FeedbackDetailLevel) -> String {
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
fn create_tip_message(metric: &AggregatedMetric, feedback_detail_level: FeedbackDetailLevel) -> String {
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
pub(crate) fn is_active_plan_exists(conn: &Connection, game_id: &str, car_class: &str) -> Result<bool, String> {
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
pub(crate) fn get_training_plan_status(conn: &Connection, training_plan_id: &str) -> Result<String, String> {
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
pub(crate) fn set_training_plan_cancelled(conn: &Connection, training_plan_id: &str, current_time: &str) -> Result<(), String> {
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
pub(crate) fn set_training_plan_result_seen(conn: &Connection, training_plan_id: &str, current_time: &str) -> Result<(), String> {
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
    session_date: &str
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
    let updated_workout_count = conn.execute(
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
    let updated_week_count = conn.execute(
        "UPDATE training_weeks
        SET status = CASE WHEN status = 'not started' THEN 'in progress' ELSE status END,
            started_at = CASE WHEN status = 'not started' THEN ?2 ELSE started_at END,
            last_updated_at = ?2
        WHERE id = ?1 AND training_id = ?3 AND status IN ('not started', 'in progress')",
        params![workout.training_week_id, current_time, workout.training_plan_id],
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
    let updated_plan_count = conn.execute(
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
    let finished_plan_count = conn.execute(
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
