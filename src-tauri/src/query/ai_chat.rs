use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::query::{
    session_ai::get_session_ai_analysis_by_id, training::get_training_plan_ai_enhancement_by_id,
};
use crate::structs::{
    AnalysisFeedback, AnalysisMetrics, SessionAiAnalysisOutput, SessionAiAnalysisStatus,
    TrainingPlanAiStatus,
};

/** Maximum number of sessions to list by the tool. */
const MAX_SESSION_LIST_LIMIT: u8 = 20;
/** Maximum number of active training plans to list by the tool. */
const MAX_ACTIVE_PLAN_LIMIT: u8 = 10;
/** Maximum date range in days for queries by the tool. */
const MAX_DATE_RANGE_DAYS: i64 = 365;
/** Penalty used to calculate the pace consistency score. */
const PACE_VARIATION_PENALTY: f64 = 8.0;

#[derive(Debug)]
pub(crate) struct ChatToolQueryError {
    pub code: &'static str,
    pub message: String,
    pub internal: bool,
}

impl ChatToolQueryError {
    fn invalid(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            internal: false,
        }
    }

    fn database(error: impl std::fmt::Display) -> Self {
        Self {
            code: "database_error",
            message: format!("The requested local data could not be read: {error}"),
            internal: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct SessionSummary {
    session_id: String,
    status: String,
    session_type: String,
    conditions: String,
    started_at: String,
    ended_at: String,
    game_id: String,
    game_name: String,
    game_abbreviation: String,
    layout_id: String,
    track_name: String,
    layout_name: String,
    car_id: String,
    car_name: String,
    car_class: String,
    total_lap_count: usize,
    valid_lap_count: usize,
}

#[derive(Debug, Clone, Serialize)]
struct LapStatistics {
    valid_lap_count: usize,
    best_lap_time_ms: Option<i32>,
    average_lap_time_ms: Option<f64>,
    median_lap_time_ms: Option<f64>,
    standard_deviation_ms: Option<f64>,
    variation_percentage: Option<f64>,
    consistency_score: Option<f64>,
}

#[derive(Debug, Serialize)]
struct SessionStatisticsResult {
    session: SessionSummary,
    statistics: LapStatistics,
}

#[derive(Debug, Serialize)]
struct AiInterpretationView {
    status: SessionAiAnalysisStatus,
    output: Option<SessionAiAnalysisOutput>,
}

#[derive(Debug, Serialize)]
struct SessionAnalysisResult {
    session: SessionSummary,
    deterministic_analysis_status: String,
    deterministic_analysis_generated_at: Option<String>,
    reference_lap_id: Option<String>,
    metrics: Vec<AnalysisMetrics>,
    feedback: Vec<AnalysisFeedback>,
    ai_interpretation: Option<AiInterpretationView>,
}

#[derive(Debug, Serialize)]
struct SessionComparisonDeltas {
    valid_lap_count: i64,
    best_lap_time_ms: Option<f64>,
    average_lap_time_ms: Option<f64>,
    median_lap_time_ms: Option<f64>,
    standard_deviation_ms: Option<f64>,
    variation_percentage: Option<f64>,
    consistency_score: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
struct LapSummary {
    lap_id: String,
    session_id: String,
    lap_number: i32,
    is_valid: bool,
    game_id: String,
    game_name: String,
    game_abbreviation: String,
    layout_id: String,
    track_name: String,
    layout_name: String,
    car_id: String,
    car_name: String,
    car_class: String,
    lap_time_ms: i32,
    sector1_time_ms: i32,
    sector2_time_ms: i32,
    sector3_time_ms: i32,
}

#[derive(Debug, Serialize)]
struct LapComparisonDeltas {
    lap_time_ms: i32,
    sector1_time_ms: i32,
    sector2_time_ms: i32,
    sector3_time_ms: i32,
}

#[derive(Debug, Serialize)]
struct TrainingWeekView {
    week_id: String,
    week_number: i32,
    name: String,
    description: Option<String>,
    objective: Option<String>,
    status: String,
    scheduled_start_date: String,
    scheduled_end_date: String,
}

#[derive(Debug, Serialize)]
struct WorkoutView {
    workout_id: String,
    order_number: i32,
    name: String,
    instructions: Option<String>,
    success_criteria: Option<String>,
    duration_minutes: i32,
    layout_id: Option<String>,
    track_name: Option<String>,
    layout_name: Option<String>,
    status: String,
}

#[derive(Debug, Serialize)]
struct ActiveTrainingPlanView {
    plan_id: String,
    game_id: String,
    game_name: String,
    car_class: String,
    focus_metric_id: String,
    name: String,
    description: Option<String>,
    status: String,
    current_week: Option<TrainingWeekView>,
    next_workout: Option<WorkoutView>,
    ai_enhancement_status: Option<TrainingPlanAiStatus>,
}

/**
 * Lists the given number of sessions within the specified date range.
 *
 * # Returns
 * A JSON value containing the bounded list of sessions, the exact number of matching sessions,
 * whether the list was truncated, and the total and valid lap counts for each returned session.
 */
pub(crate) fn list_sessions(
    conn: &Connection,
    start_date: &str,
    end_date: &str,
    limit: u8,
) -> Result<Value, ChatToolQueryError> {
    let (start, end) = validate_date_range(start_date, end_date)?;
    if !(1..=MAX_SESSION_LIST_LIMIT).contains(&limit) {
        return Err(ChatToolQueryError::invalid(
            "invalid_limit",
            "Session list limit must be between 1 and 20.",
        ));
    }

    let total_matching_sessions = conn
        .query_row(
            "SELECT COUNT(*)
             FROM sessions s
             INNER JOIN games g ON g.id = s.game_id
             INNER JOIN track_layouts tl ON tl.id = s.layout_id
             INNER JOIN tracks t ON t.id = tl.track_id
             INNER JOIN cars c ON c.id = s.car_id
             WHERE date(s.ended_at) >= ?1 AND date(s.ended_at) <= ?2",
            params![start.to_string(), end.to_string()],
            |row| row.get::<_, i64>(0),
        )
        .map_err(ChatToolQueryError::database)?;

    let mut statement = conn
        .prepare(
            "SELECT s.id, s.status, s.session_type, s.conditions, s.started_at, s.ended_at,
                    s.game_id, g.name, g.abbreviation, s.layout_id, t.name, tl.name,
                    s.car_id, c.name, c.class,
                    COUNT(l.id),
                    SUM(CASE WHEN l.is_valid = 1 AND l.lap_time > 0 THEN 1 ELSE 0 END)
             FROM sessions s
             INNER JOIN games g ON g.id = s.game_id
             INNER JOIN track_layouts tl ON tl.id = s.layout_id
             INNER JOIN tracks t ON t.id = tl.track_id
             INNER JOIN cars c ON c.id = s.car_id
             LEFT JOIN laps l ON l.session_id = s.id
             WHERE date(s.ended_at) >= ?1 AND date(s.ended_at) <= ?2
             GROUP BY s.id
             ORDER BY s.ended_at DESC, s.id ASC
             LIMIT ?3",
        )
        .map_err(ChatToolQueryError::database)?;

    let sessions = statement
        .query_map(
            params![start.to_string(), end.to_string(), i64::from(limit)],
            session_summary_from_row,
        )
        .map_err(ChatToolQueryError::database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(ChatToolQueryError::database)?;

    let returned_session_count = sessions.len();
    let total_matching_sessions = usize::try_from(total_matching_sessions).unwrap_or_default();
    serde_json::to_value(json!({
        "sessions": sessions,
        "total_matching_sessions": total_matching_sessions,
        "returned_session_count": returned_session_count,
        "truncated": total_matching_sessions > returned_session_count
    }))
    .map_err(ChatToolQueryError::database)
}

/**
 * Retrieves the analysis for a specific session, including deterministic analysis,
 * metrics, feedback and AI interpretation.
 *
 * # Returns
 * A JSON value containing the session analysis result.
 */
pub(crate) fn get_session_analysis(
    conn: &Connection,
    session_id: &str,
) -> Result<Value, ChatToolQueryError> {
    let session = get_session_summary(conn, session_id)?;
    let (analysis_status, generated_at, reference_lap_id, metrics_json, feedback_json) = conn
        .query_row(
            "SELECT analysis_status, analysis_generated_at, reference_lap_id,
                    analysis_metrics, analysis_feedback
             FROM sessions WHERE id = ?1",
            [session_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )
        .map_err(ChatToolQueryError::database)?;

    let metrics = serde_json::from_str::<Vec<AnalysisMetrics>>(&metrics_json)
        .map_err(ChatToolQueryError::database)?;
    let feedback = serde_json::from_str::<Vec<AnalysisFeedback>>(&feedback_json)
        .map_err(ChatToolQueryError::database)?;
    let ai_interpretation = get_session_ai_analysis_by_id(conn, session_id)
        .map_err(ChatToolQueryError::database)?
        .map(|analysis| AiInterpretationView {
            status: analysis.status,
            output: analysis.output,
        });

    serde_json::to_value(SessionAnalysisResult {
        session,
        deterministic_analysis_status: analysis_status,
        deterministic_analysis_generated_at: generated_at,
        reference_lap_id,
        metrics,
        feedback,
        ai_interpretation,
    })
    .map_err(ChatToolQueryError::database)
}

/**
 * Calculates lap statistics for a specific session.
 *
 * # Returns
 * A JSON value containing the session summary and its lap statistics.
 */
pub(crate) fn calculate_session_lap_stats(
    conn: &Connection,
    session_id: &str,
) -> Result<Value, ChatToolQueryError> {
    let session = get_session_summary(conn, session_id)?;
    let statistics = lap_statistics(conn, session_id)?;

    serde_json::to_value(SessionStatisticsResult {
        session,
        statistics,
    })
    .map_err(ChatToolQueryError::database)
}

/**
 * Compares two sessions based on their lap statistics.
 *
 * # Returns
 * A JSON value containing the summaries and statistics of both sessions,
 * along with the deltas (differences) between the second and first session.
 */
pub(crate) fn compare_sessions(
    conn: &Connection,
    session_ids: &[String],
) -> Result<Value, ChatToolQueryError> {
    validate_pair(session_ids, "session")?;
    let first_summary = get_session_summary(conn, &session_ids[0])?;
    let second_summary = get_session_summary(conn, &session_ids[1])?;
    if first_summary.layout_id != second_summary.layout_id {
        return Err(ChatToolQueryError::invalid(
            "incompatible_layouts",
            "Sessions can only be compared when they have the same track layout.",
        ));
    }

    let first_stats = lap_statistics(conn, &first_summary.session_id)?;
    let second_stats = lap_statistics(conn, &second_summary.session_id)?;
    let deltas = SessionComparisonDeltas {
        valid_lap_count: second_stats.valid_lap_count as i64 - first_stats.valid_lap_count as i64,
        best_lap_time_ms: optional_delta(
            first_stats.best_lap_time_ms.map(f64::from),
            second_stats.best_lap_time_ms.map(f64::from),
        ),
        average_lap_time_ms: optional_delta(
            first_stats.average_lap_time_ms,
            second_stats.average_lap_time_ms,
        ),
        median_lap_time_ms: optional_delta(
            first_stats.median_lap_time_ms,
            second_stats.median_lap_time_ms,
        ),
        standard_deviation_ms: optional_delta(
            first_stats.standard_deviation_ms,
            second_stats.standard_deviation_ms,
        ),
        variation_percentage: optional_delta(
            first_stats.variation_percentage,
            second_stats.variation_percentage,
        ),
        consistency_score: optional_delta(
            first_stats.consistency_score,
            second_stats.consistency_score,
        ),
    };

    Ok(json!({
        "first": { "session": first_summary, "statistics": first_stats },
        "second": { "session": second_summary, "statistics": second_stats },
        "deltas_second_minus_first": deltas
    }))
}

/**
 * Compares two laps and returns their details along with the differences between them.
 */
pub(crate) fn compare_laps(
    conn: &Connection,
    lap_ids: &[String],
) -> Result<Value, ChatToolQueryError> {
    validate_pair(lap_ids, "lap")?;
    let first_summary = get_lap_summary(conn, &lap_ids[0])?;
    let second_summary = get_lap_summary(conn, &lap_ids[1])?;
    if first_summary.layout_id != second_summary.layout_id {
        return Err(ChatToolQueryError::invalid(
            "incompatible_layouts",
            "Laps can only be compared when they have the same track layout.",
        ));
    }

    if first_summary.lap_time_ms <= 0 || second_summary.lap_time_ms <= 0 {
        return Err(ChatToolQueryError::invalid(
            "untimed_lap",
            "Both laps must have a recorded lap time.",
        ));
    }

    let deltas = LapComparisonDeltas {
        lap_time_ms: second_summary.lap_time_ms - first_summary.lap_time_ms,
        sector1_time_ms: second_summary.sector1_time_ms - first_summary.sector1_time_ms,
        sector2_time_ms: second_summary.sector2_time_ms - first_summary.sector2_time_ms,
        sector3_time_ms: second_summary.sector3_time_ms - first_summary.sector3_time_ms,
    };

    Ok(json!({
        "first": first_summary,
        "second": second_summary,
        "deltas_second_minus_first": deltas
    }))
}

/**
 * Retrieves the active training plans up to the specified limit.
 *
 * # Returns
 * A JSON value containing the list of active training plans, each with its details
 * and AI enhancement status.
 */
pub(crate) fn get_active_training_plans(
    conn: &Connection,
    limit: u8,
) -> Result<Value, ChatToolQueryError> {
    if !(1..=MAX_ACTIVE_PLAN_LIMIT).contains(&limit) {
        return Err(ChatToolQueryError::invalid(
            "invalid_limit",
            "Training plan limit must be between 1 and 10.",
        ));
    }

    let mut statement = conn
        .prepare(
            "SELECT p.id, p.game_id, g.name, p.car_class, p.focus_metric_id,
                    p.name, p.description, p.status
             FROM training_plans p
             INNER JOIN games g ON g.id = p.game_id
             WHERE p.status IN ('not started', 'in progress')
             ORDER BY COALESCE(p.last_updated_at, p.created_at) DESC, p.id ASC
             LIMIT ?1",
        )
        .map_err(ChatToolQueryError::database)?;

    let plan_rows = statement
        .query_map([i64::from(limit)], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
            ))
        })
        .map_err(ChatToolQueryError::database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(ChatToolQueryError::database)?;

    let mut plans = Vec::with_capacity(plan_rows.len());
    for (plan_id, game_id, game_name, car_class, focus_metric_id, name, description, status) in
        plan_rows
    {
        let enhancement = get_training_plan_ai_enhancement_by_id(conn, &plan_id)
            .map_err(ChatToolQueryError::database)?;
        let completed_output = enhancement
            .as_ref()
            .filter(|value| value.status == TrainingPlanAiStatus::Completed)
            .and_then(|value| value.output.as_ref());

        let week_row = conn
            .query_row(
                "SELECT id, week_number, name, description, status,
                        scheduled_start_date, scheduled_end_date
                 FROM training_weeks
                 WHERE training_id = ?1 AND status IN ('not started', 'in progress')
                 ORDER BY CASE status WHEN 'in progress' THEN 0 ELSE 1 END,
                          week_number ASC
                 LIMIT 1",
                [&plan_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i32>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(ChatToolQueryError::database)?;

        let (current_week, next_workout) = if let Some((
            week_id,
            week_number,
            week_name,
            week_description,
            week_status,
            scheduled_start_date,
            scheduled_end_date,
        )) = week_row
        {
            let week_enhancement = completed_output
                .and_then(|output| output.weeks.iter().find(|week| week.week_id == week_id));
            let workout_row = conn
                .query_row(
                    "SELECT w.id, w.order_number, w.name, w.description, w.duration,
                            w.layout_id, t.name, tl.name, w.status
                     FROM workouts w
                     LEFT JOIN track_layouts tl ON tl.id = w.layout_id
                     LEFT JOIN tracks t ON t.id = tl.track_id
                     WHERE w.training_week_id = ?1
                       AND w.status IN ('not started', 'in progress')
                     ORDER BY CASE w.status WHEN 'in progress' THEN 0 ELSE 1 END,
                              w.order_number ASC
                     LIMIT 1",
                    [&week_id],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i32>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, Option<String>>(3)?,
                            row.get::<_, i32>(4)?,
                            row.get::<_, Option<String>>(5)?,
                            row.get::<_, Option<String>>(6)?,
                            row.get::<_, Option<String>>(7)?,
                            row.get::<_, String>(8)?,
                        ))
                    },
                )
                .optional()
                .map_err(ChatToolQueryError::database)?;

            let workout = workout_row.map(
                |(
                    workout_id,
                    order_number,
                    workout_name,
                    workout_description,
                    duration,
                    layout_id,
                    track_name,
                    layout_name,
                    workout_status,
                )| {
                    let workout_enhancement = week_enhancement.and_then(|week| {
                        week.workouts
                            .iter()
                            .find(|workout| workout.workout_id == workout_id)
                    });

                    WorkoutView {
                        workout_id,
                        order_number,
                        name: workout_name,
                        instructions: workout_enhancement
                            .map(|value| value.instructions.clone())
                            .or(workout_description),
                        success_criteria: workout_enhancement
                            .map(|value| value.success_criteria.clone()),
                        duration_minutes: duration,
                        layout_id,
                        track_name,
                        layout_name,
                        status: workout_status,
                    }
                },
            );

            (
                Some(TrainingWeekView {
                    week_id,
                    week_number,
                    name: week_name,
                    description: week_enhancement
                        .map(|value| value.description.clone())
                        .or(week_description),
                    objective: week_enhancement.map(|value| value.objective.clone()),
                    status: week_status,
                    scheduled_start_date,
                    scheduled_end_date,
                }),
                workout,
            )
        } else {
            (None, None)
        };

        plans.push(ActiveTrainingPlanView {
            plan_id,
            game_id,
            game_name,
            car_class,
            focus_metric_id,
            name: completed_output
                .map(|output| output.plan_name.clone())
                .unwrap_or(name),
            description: completed_output
                .map(|output| output.plan_description.clone())
                .or(description),
            status,
            current_week,
            next_workout,
            ai_enhancement_status: enhancement.map(|value| value.status),
        });
    }

    Ok(json!({ "training_plans": plans }))
}

/**
 * Validates that the provided start and end dates are in the correct format and within the allowed range.
 *
 * # Arguments
 * * `start_date` - The start date as a string in the format "YYYY-MM-DD".
 * * `end_date` - The end date as a string in the format "YYYY-MM-DD".
 *
 * # Returns
 * A tuple containing the parsed start and end dates as `NaiveDate` if valid, or an error otherwise.
 */
fn validate_date_range(
    start_date: &str,
    end_date: &str,
) -> Result<(NaiveDate, NaiveDate), ChatToolQueryError> {
    let start = NaiveDate::parse_from_str(start_date, "%Y-%m-%d").map_err(|_| {
        ChatToolQueryError::invalid("invalid_date", "start_date must use YYYY-MM-DD format.")
    })?;
    let end = NaiveDate::parse_from_str(end_date, "%Y-%m-%d").map_err(|_| {
        ChatToolQueryError::invalid("invalid_date", "end_date must use YYYY-MM-DD format.")
    })?;
    let days = (end - start).num_days();

    if days < 0 {
        return Err(ChatToolQueryError::invalid(
            "invalid_date_range",
            "start_date must not be after end_date.",
        ));
    }

    if days > MAX_DATE_RANGE_DAYS {
        return Err(ChatToolQueryError::invalid(
            "date_range_too_large",
            format!(
                "The session date range may contain at most {} calendar days.",
                MAX_DATE_RANGE_DAYS + 1
            ),
        ));
    }

    Ok((start, end))
}

/**
 * Validates that the provided slice contains exactly two unique values.
 *
 * # Returns
 * `Ok(())` if the slice contains exactly two unique values, or an error otherwise.
 */
fn validate_pair(values: &[String], name: &str) -> Result<(), ChatToolQueryError> {
    if values.len() != 2 {
        return Err(ChatToolQueryError::invalid(
            "invalid_cardinality",
            format!("Exactly two {name} IDs are required."),
        ));
    }

    if values[0] == values[1] {
        return Err(ChatToolQueryError::invalid(
            "duplicate_ids",
            format!("The two {name} IDs must be different."),
        ));
    }

    Ok(())
}

/** Converts a database row into a `SessionSummary` instance. */
fn session_summary_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionSummary> {
    let total_lap_count = row.get::<_, i64>(15)?;
    let valid_lap_count = row.get::<_, i64>(16)?;
    Ok(SessionSummary {
        session_id: row.get(0)?,
        status: row.get(1)?,
        session_type: row.get(2)?,
        conditions: row.get(3)?,
        started_at: row.get(4)?,
        ended_at: row.get(5)?,
        game_id: row.get(6)?,
        game_name: row.get(7)?,
        game_abbreviation: row.get(8)?,
        layout_id: row.get(9)?,
        track_name: row.get(10)?,
        layout_name: row.get(11)?,
        car_id: row.get(12)?,
        car_name: row.get(13)?,
        car_class: row.get(14)?,
        total_lap_count: usize::try_from(total_lap_count).unwrap_or_default(),
        valid_lap_count: usize::try_from(valid_lap_count).unwrap_or_default(),
    })
}

/** Retrieves the summary of a session by its ID. */
fn get_session_summary(
    conn: &Connection,
    session_id: &str,
) -> Result<SessionSummary, ChatToolQueryError> {
    conn.query_row(
        "SELECT s.id, s.status, s.session_type, s.conditions, s.started_at, s.ended_at,
                s.game_id, g.name, g.abbreviation, s.layout_id, t.name, tl.name,
                s.car_id, c.name, c.class,
                COUNT(l.id),
                SUM(CASE WHEN l.is_valid = 1 AND l.lap_time > 0 THEN 1 ELSE 0 END)
         FROM sessions s
         INNER JOIN games g ON g.id = s.game_id
         INNER JOIN track_layouts tl ON tl.id = s.layout_id
         INNER JOIN tracks t ON t.id = tl.track_id
         INNER JOIN cars c ON c.id = s.car_id
         LEFT JOIN laps l ON l.session_id = s.id
         WHERE s.id = ?1
         GROUP BY s.id",
        [session_id],
        session_summary_from_row,
    )
    .optional()
    .map_err(ChatToolQueryError::database)?
    .ok_or_else(|| {
        ChatToolQueryError::invalid(
            "session_not_found",
            format!("Session '{session_id}' was not found."),
        )
    })
}

/** Retrieves the summary of a lap by its ID. */
fn get_lap_summary(conn: &Connection, lap_id: &str) -> Result<LapSummary, ChatToolQueryError> {
    conn.query_row(
        "SELECT l.id, l.session_id, l.lap_number, l.is_valid,
                s.game_id, g.name, g.abbreviation, s.layout_id, t.name, tl.name,
                s.car_id, c.name, c.class, l.lap_time, l.sector1_time,
                l.sector2_time, l.sector3_time
         FROM laps l
         INNER JOIN sessions s ON s.id = l.session_id
         INNER JOIN games g ON g.id = s.game_id
         INNER JOIN track_layouts tl ON tl.id = s.layout_id
         INNER JOIN tracks t ON t.id = tl.track_id
         INNER JOIN cars c ON c.id = s.car_id
         WHERE l.id = ?1",
        [lap_id],
        |row| {
            Ok(LapSummary {
                lap_id: row.get(0)?,
                session_id: row.get(1)?,
                lap_number: row.get(2)?,
                is_valid: row.get(3)?,
                game_id: row.get(4)?,
                game_name: row.get(5)?,
                game_abbreviation: row.get(6)?,
                layout_id: row.get(7)?,
                track_name: row.get(8)?,
                layout_name: row.get(9)?,
                car_id: row.get(10)?,
                car_name: row.get(11)?,
                car_class: row.get(12)?,
                lap_time_ms: row.get(13)?,
                sector1_time_ms: row.get(14)?,
                sector2_time_ms: row.get(15)?,
                sector3_time_ms: row.get(16)?,
            })
        },
    )
    .optional()
    .map_err(ChatToolQueryError::database)?
    .ok_or_else(|| {
        ChatToolQueryError::invalid("lap_not_found", format!("Lap '{lap_id}' was not found."))
    })
}

/** Retrieves lap statistics for a given session. */
fn lap_statistics(
    conn: &Connection,
    session_id: &str,
) -> Result<LapStatistics, ChatToolQueryError> {
    let mut statement = conn
        .prepare(
            "SELECT lap_time FROM laps
             WHERE session_id = ?1 AND is_valid = 1 AND lap_time > 0
             ORDER BY lap_time ASC",
        )
        .map_err(ChatToolQueryError::database)?;
    let lap_times = statement
        .query_map([session_id], |row| row.get::<_, i32>(0))
        .map_err(ChatToolQueryError::database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(ChatToolQueryError::database)?;

    if lap_times.is_empty() {
        return Ok(LapStatistics {
            valid_lap_count: 0,
            best_lap_time_ms: None,
            average_lap_time_ms: None,
            median_lap_time_ms: None,
            standard_deviation_ms: None,
            variation_percentage: None,
            consistency_score: None,
        });
    }

    let count = lap_times.len();
    let average = lap_times.iter().map(|value| f64::from(*value)).sum::<f64>() / count as f64;
    let median = if count % 2 == 1 {
        f64::from(lap_times[count / 2])
    } else {
        (f64::from(lap_times[count / 2 - 1]) + f64::from(lap_times[count / 2])) / 2.0
    };
    let standard_deviation = (count >= 2).then(|| {
        let variance = lap_times
            .iter()
            .map(|value| (f64::from(*value) - average).powi(2))
            .sum::<f64>()
            / (count - 1) as f64;
        variance.sqrt()
    });
    let variation = standard_deviation.map(|value| value / median * 100.0);
    let consistency = variation.map(|value| (100.0 - value * PACE_VARIATION_PENALTY).clamp(0.0, 100.0));

    Ok(LapStatistics {
        valid_lap_count: count,
        best_lap_time_ms: lap_times.first().copied(),
        average_lap_time_ms: Some(round_three(average)),
        median_lap_time_ms: Some(round_three(median)),
        standard_deviation_ms: standard_deviation.map(round_three),
        variation_percentage: variation.map(round_three),
        consistency_score: consistency.map(round_three),
    })
}

/** Returns the rounded difference between two optional values, or `None` if either is `None`. */
fn optional_delta(first: Option<f64>, second: Option<f64>) -> Option<f64> {
    first
        .zip(second)
        .map(|(first, second)| round_three(second - first))
}

/** Rounds a floating-point value to three decimal places. */
fn round_three(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::database_with_connection;

    /** Returns a database connection for chat-related tests. */
    fn chat_connection() -> Connection {
        let connection = database_with_connection();
        connection
            .execute_batch(
                r#"CREATE TABLE tracks (
                    id TEXT PRIMARY KEY, name TEXT, abbreviation TEXT, is_clockwise INTEGER
                 );
                 CREATE TABLE track_layouts (
                    id TEXT PRIMARY KEY, track_id TEXT, name TEXT, length INTEGER, turns INTEGER
                 );
                 INSERT INTO tracks VALUES ('track-1', 'Spa', 'SPA', 1);
                 INSERT INTO tracks VALUES ('track-2', 'Monza', 'MON', 1);
                 INSERT INTO track_layouts VALUES ('layout-1', 'track-1', 'GP', 7004, 20);
                 INSERT INTO track_layouts VALUES ('layout-2', 'track-2', 'GP', 5793, 11);
                 INSERT INTO sessions VALUES
                    ('session-1', NULL, 'game-1', 'layout-1', 'car-1', 'completed', 300000,
                     'practice', 0, '2026-01-01T10:00:00Z', '2026-01-01T11:00:00Z',
                     'dry', 25.0, 'completed', '2026-01-01T11:01:00Z', 'lap-1', '[]', '[]',
                     0, 0, NULL, NULL, NULL, 0),
                    ('session-2', NULL, 'game-1', 'layout-1', 'car-2', 'completed', 300000,
                     'practice', 0, '2026-01-02T10:00:00Z', '2026-01-02T11:00:00Z',
                     'dry', 25.0, 'completed', '2026-01-02T11:01:00Z', 'lap-4', '[]', '[]',
                     0, 0, NULL, NULL, NULL, 0),
                    ('session-3', NULL, 'game-1', 'layout-2', 'car-1', 'completed', 300000,
                     'practice', 0, '2026-01-03T10:00:00Z', '2026-01-03T11:00:00Z',
                     'dry', 25.0, 'completed', NULL, NULL, '[]', '[]',
                     0, 0, NULL, NULL, NULL, 0);
                 INSERT INTO laps VALUES
                    ('lap-1', 'session-1', 1, 90000, 30000, 30000, 30000, 1, NULL,
                     'dry', 'clear', 20, 30, 'optimal', 1, 0, 'north'),
                    ('lap-2', 'session-1', 2, 91000, 30000, 30500, 30500, 1, NULL,
                     'dry', 'clear', 20, 30, 'optimal', 1, 0, 'north'),
                    ('lap-3', 'session-1', 3, 120000, 40000, 40000, 40000, 0, NULL,
                     'dry', 'clear', 20, 30, 'optimal', 1, 0, 'north'),
                    ('lap-4', 'session-2', 1, 89500, 29500, 30000, 30000, 1, NULL,
                     'dry', 'clear', 20, 30, 'optimal', 1, 0, 'north'),
                    ('lap-5', 'session-3', 1, 88000, 29000, 29000, 30000, 1, NULL,
                     'dry', 'clear', 20, 30, 'optimal', 1, 0, 'north');
                 INSERT INTO training_plans (
                    id, game_id, car_class, focus_metric_id, name, description, status,
                    created_at, last_updated_at
                 ) VALUES (
                    'plan-1', 'game-1', 'GT3', 'pace_consistency', 'Original plan',
                    'Original description', 'in progress', '2026-01-01', '2026-01-02'
                 );
                 INSERT INTO training_weeks (
                    id, training_id, week_number, name, description, status,
                    scheduled_start_date, scheduled_end_date, last_updated_at
                 ) VALUES (
                    'week-1', 'plan-1', 1, 'Week 1', 'Original week', 'in progress',
                    '2026-01-01', '2026-01-07', '2026-01-02'
                 );
                 INSERT INTO workouts (
                    id, training_week_id, order_number, name, description, duration,
                    layout_id, status, last_updated_at
                 ) VALUES (
                    'workout-1', 'week-1', 1, 'Original workout', 'Original instructions',
                    25, 'layout-1', 'in progress', '2026-01-02'
                 );
                 INSERT INTO training_plan_ai_enhancements (
                    training_plan_id, status, generation_id, output_json, model_id,
                    model_revision, prompt_version, requested_at, completed_at
                 ) VALUES (
                    'plan-1', 'completed', 'generation-1',
                    '{"plan_name":"AI plan","plan_description":"AI description","weeks":[{"week_id":"week-1","description":"AI week","objective":"Repeatable pace","workouts":[{"workout_id":"workout-1","instructions":"AI instructions","success_criteria":"Three consistent laps"}]}]}',
                    'model-1', 'revision-1', 'training_plan.v1',
                    '2026-01-02T10:00:00Z', '2026-01-02T10:01:00Z'
                 );"#,
            )
            .unwrap();

        connection
    }

    #[test]
    fn date_range_validation_accepts_366_days_and_rejects_invalid_ranges() {
        assert!(validate_date_range("2025-01-01", "2026-01-01").is_ok());
        assert_eq!(
            validate_date_range("2025-01-01", "2026-01-02")
                .unwrap_err()
                .code,
            "date_range_too_large"
        );
        assert_eq!(
            validate_date_range("2026-01-02", "2026-01-01")
                .unwrap_err()
                .code,
            "invalid_date_range"
        );
        assert_eq!(
            validate_date_range("01/01/2026", "2026-01-02")
                .unwrap_err()
                .code,
            "invalid_date"
        );
    }

    #[test]
    fn session_listing_is_bounded_filtered_and_newest_first() {
        let connection = chat_connection();
        let result = list_sessions(&connection, "2026-01-01", "2026-01-02", 20).unwrap();
        let sessions = result["sessions"].as_array().unwrap();

        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0]["session_id"], "session-2");
        assert_eq!(sessions[1]["valid_lap_count"], 2);
        assert_eq!(result["total_matching_sessions"], 2);
        assert_eq!(result["returned_session_count"], 2);
        assert_eq!(result["truncated"], false);

        let limited = list_sessions(&connection, "2026-01-01", "2026-01-02", 1).unwrap();
        assert_eq!(limited["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(limited["total_matching_sessions"], 2);
        assert_eq!(limited["returned_session_count"], 1);
        assert_eq!(limited["truncated"], true);
        assert_eq!(
            list_sessions(&connection, "2026-01-01", "2026-01-02", 0)
                .unwrap_err()
                .code,
            "invalid_limit"
        );
        assert_eq!(
            list_sessions(&connection, "2026-01-01", "2026-01-02", 21)
                .unwrap_err()
                .code,
            "invalid_limit"
        );
        assert!(result.to_string().find("telemetry").is_none());
    }

    #[test]
    fn lap_statistics_use_only_valid_timed_laps_and_sample_deviation() {
        let connection = chat_connection();
        let statistics = lap_statistics(&connection, "session-1").unwrap();
        assert_eq!(statistics.valid_lap_count, 2);
        assert_eq!(statistics.best_lap_time_ms, Some(90_000));
        assert_eq!(statistics.average_lap_time_ms, Some(90_500.0));
        assert_eq!(statistics.median_lap_time_ms, Some(90_500.0));
        assert_eq!(statistics.standard_deviation_ms, Some(707.107));
        assert_eq!(statistics.variation_percentage, Some(0.781));
        assert_eq!(statistics.consistency_score, Some(93.749));

        let single = lap_statistics(&connection, "session-2").unwrap();
        assert_eq!(single.valid_lap_count, 1);
        assert_eq!(single.standard_deviation_ms, None);
        assert_eq!(single.consistency_score, None);

        connection
            .execute("UPDATE laps SET lap_time = 0 WHERE session_id = 'session-2'", [])
            .unwrap();
        let empty = lap_statistics(&connection, "session-2").unwrap();
        assert_eq!(empty.valid_lap_count, 0);
        assert_eq!(empty.best_lap_time_ms, None);
        assert_eq!(empty.average_lap_time_ms, None);
    }

    #[test]
    fn comparisons_require_exact_distinct_ids_and_matching_layouts() {
        let connection = chat_connection();
        let compared =
            compare_sessions(&connection, &["session-1".into(), "session-2".into()]).unwrap();
        assert_eq!(
            compared["deltas_second_minus_first"]["best_lap_time_ms"],
            -500.0
        );
        assert_eq!(
            compare_sessions(&connection, &["session-1".into()])
                .unwrap_err()
                .code,
            "invalid_cardinality"
        );
        assert_eq!(
            compare_sessions(&connection, &["session-1".into(), "session-1".into()])
                .unwrap_err()
                .code,
            "duplicate_ids"
        );
        assert_eq!(
            compare_sessions(&connection, &["session-1".into(), "session-3".into()])
                .unwrap_err()
                .code,
            "incompatible_layouts"
        );

        let laps = compare_laps(&connection, &["lap-1".into(), "lap-4".into()]).unwrap();
        assert_eq!(laps["deltas_second_minus_first"]["lap_time_ms"], -500);
        assert_eq!(laps["deltas_second_minus_first"]["sector1_time_ms"], -500);
        assert!(laps["first"]["game_name"].is_string());
        assert!(laps["first"]["car_name"].is_string());
        assert_eq!(laps["first"]["track_name"], "Spa");
        assert_eq!(
            compare_laps(&connection, &["lap-1".into(), "lap-5".into()])
                .unwrap_err()
                .code,
            "incompatible_layouts"
        );
        assert_eq!(
            compare_laps(&connection, &["lap-1".into()])
                .unwrap_err()
                .code,
            "invalid_cardinality"
        );
        assert_eq!(
            compare_laps(&connection, &["lap-1".into(), "lap-1".into()])
                .unwrap_err()
                .code,
            "duplicate_ids"
        );
        connection
            .execute("UPDATE laps SET lap_time = 0 WHERE id = 'lap-4'", [])
            .unwrap();
        assert_eq!(
            compare_laps(&connection, &["lap-1".into(), "lap-4".into()])
                .unwrap_err()
                .code,
            "untimed_lap"
        );
    }

    #[test]
    fn tools_report_missing_ids_and_internal_database_failures() {
        let connection = chat_connection();

        assert_eq!(
            get_session_analysis(&connection, "missing-session")
                .unwrap_err()
                .code,
            "session_not_found"
        );
        assert_eq!(
            calculate_session_lap_stats(&connection, "missing-session")
                .unwrap_err()
                .code,
            "session_not_found"
        );
        assert_eq!(
            compare_sessions(
                &connection,
                &["session-1".into(), "missing-session".into()]
            )
            .unwrap_err()
            .code,
            "session_not_found"
        );
        assert_eq!(
            compare_laps(&connection, &["lap-1".into(), "missing-lap".into()])
                .unwrap_err()
                .code,
            "lap_not_found"
        );

        connection.execute("DROP TABLE sessions", []).unwrap();
        let error = list_sessions(&connection, "2026-01-01", "2026-01-02", 1).unwrap_err();
        assert_eq!(error.code, "database_error");
        assert!(error.internal);
    }

    #[test]
    fn active_training_plans_include_current_workout_and_ai_overlays() {
        let connection = chat_connection();
        let result = get_active_training_plans(&connection, 10).unwrap();
        let plan = &result["training_plans"][0];

        assert_eq!(plan["name"], "AI plan");
        assert_eq!(plan["description"], "AI description");
        assert_eq!(plan["ai_enhancement_status"], "completed");
        assert_eq!(plan["current_week"]["description"], "AI week");
        assert_eq!(plan["current_week"]["objective"], "Repeatable pace");
        assert_eq!(plan["next_workout"]["status"], "in progress");
        assert_eq!(plan["next_workout"]["instructions"], "AI instructions");
        assert_eq!(
            plan["next_workout"]["success_criteria"],
            "Three consistent laps"
        );
        assert_eq!(
            get_active_training_plans(&connection, 0).unwrap_err().code,
            "invalid_limit"
        );
        assert_eq!(
            get_active_training_plans(&connection, 11).unwrap_err().code,
            "invalid_limit"
        );

        connection
            .execute(
                "UPDATE training_plan_ai_enhancements
                 SET status = 'pending', output_json = NULL
                 WHERE training_plan_id = 'plan-1'",
                [],
            )
            .unwrap();
        let pending = get_active_training_plans(&connection, 1).unwrap();
        let pending_plan = &pending["training_plans"][0];
        assert_eq!(pending_plan["ai_enhancement_status"], "pending");
        assert_eq!(pending_plan["name"], "Original plan");
        assert_eq!(pending_plan["current_week"]["description"], "Original week");
        assert!(pending_plan["current_week"]["objective"].is_null());
    }
}
