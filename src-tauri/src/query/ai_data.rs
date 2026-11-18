use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashSet},
    time::{Duration, Instant},
};

use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, TimeZone, Utc};
use rusqlite::{
    params_from_iter,
    types::{Value as SqlValue, ValueRef},
    Connection,
};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use crate::local_ai::prompts::{
    ChatDatasetV2, ChatDatePresetV2, ChatDateRangeV2, ChatFilterOperatorV2, ChatFilterV2,
    ChatMetricOperationV2, ChatMetricV2, ChatSortDirectionV2, ChatSortV2, ChatStructuredQueryV2,
    ChatTimeBucketV2,
};
use crate::query::ai_statistics::{numeric_statistics, round_three};

/** Query deadline for AI data operations in milliseconds. */
const QUERY_DEADLINE: Duration = Duration::from_millis(250);
/** Maximum number of values (rows) to scan in AI data operations. */
const MAX_SCAN_VALUES: usize = 100000;

#[derive(Debug)]
pub(crate) struct AiDataError {
    pub code: &'static str,
    pub message: String,
    pub internal: bool,
}

impl AiDataError {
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
            message: error.to_string(),
            internal: true,
        }
    }
}

/**
 * Definition of a dataset used in AI data operations.
 * Contains metadata and SQL query information for a specific dataset.
 *
 * # Fields
 * - `id`: Identifier of the dataset.
 * - `id_field`: Name of the primary key or comparison identity field.
 * - `base_sql`: Base SQL query for the dataset.
 * - `fields`: List of all fields in the dataset.
 * - `numeric`: List of numeric fields.
 * - `times`: List of time-related fields.
 * - `default_sort`: Default sorting for the dataset.
 */
#[derive(Clone, Copy)]
struct DatasetDefinition {
    id: &'static str,
    id_field: &'static str,
    base_sql: &'static str,
    fields: &'static [&'static str],
    numeric: &'static [&'static str],
    times: &'static [&'static str],
    default_sort: Option<(&'static str, ChatSortDirectionV2)>,
}

/** The fields of the session dataset used in AI data operations. */
const SESSION_FIELDS: &[&str] = &[
    "session_id",
    "status",
    "session_type",
    "is_online",
    "started_at",
    "ended_at",
    "duration_ms",
    "conditions",
    "average_air_temperature_c",
    "game_id",
    "game_name",
    "game_abbreviation",
    "layout_id",
    "track_name",
    "layout_name",
    "car_id",
    "car_name",
    "car_class",
    "total_lap_count",
    "valid_lap_count",
    "best_lap_time_ms",
    "average_lap_time_ms",
    "analysis_status",
    "analysis_generated_at",
    "reference_lap_id",
    "is_synced",
    "is_public",
    "ai_session_summary",
    "ai_main_strengths",
    "ai_main_weaknesses",
    "ai_prioritized_actions",
];

/** The numeric fields of the session dataset used in AI data operations. */
const SESSION_NUMERIC: &[&str] = &[
    "is_online",
    "duration_ms",
    "average_air_temperature_c",
    "total_lap_count",
    "valid_lap_count",
    "best_lap_time_ms",
    "average_lap_time_ms",
    "is_synced",
    "is_public",
];

/** The time-related fields of the session dataset used in AI data operations. */
const SESSION_TIMES: &[&str] = &["started_at", "ended_at", "analysis_generated_at"];

/** The fields of the lap dataset used in AI data operations. */
const LAP_FIELDS: &[&str] = &[
    "lap_id",
    "session_id",
    "lap_number",
    "lap_time_ms",
    "sector1_time_ms",
    "sector2_time_ms",
    "sector3_time_ms",
    "is_valid",
    "setup_id",
    "setup_name",
    "track_conditions",
    "weather",
    "air_temperature_c",
    "track_temperature_c",
    "grip_level",
    "rubber_level",
    "wind_speed",
    "wind_direction",
    "session_ended_at",
    "game_id",
    "game_name",
    "layout_id",
    "track_name",
    "layout_name",
    "car_id",
    "car_name",
    "car_class",
];

/** The numeric fields of the lap dataset used in AI data operations. */
const LAP_NUMERIC: &[&str] = &[
    "lap_number",
    "lap_time_ms",
    "sector1_time_ms",
    "sector2_time_ms",
    "sector3_time_ms",
    "is_valid",
    "air_temperature_c",
    "track_temperature_c",
    "rubber_level",
    "wind_speed",
];

/** The time-related fields of the lap dataset used in AI data operations. */
const LAP_TIMES: &[&str] = &["session_ended_at"];

/** The metric fields used in AI data operations. */
const METRIC_FIELDS: &[&str] = &[
    "session_id",
    "session_ended_at",
    "game_name",
    "track_name",
    "layout_name",
    "car_name",
    "car_class",
    "metric_type",
    "score",
    "raw_value",
    "unit",
    "confidence",
    "sample_count",
];

/** The numeric fields of the metric dataset used in AI data operations. */
const METRIC_NUMERIC: &[&str] = &["score", "raw_value", "confidence", "sample_count"];

/** The time-related fields of the metric dataset used in AI data operations. */
const METRIC_TIMES: &[&str] = &["session_ended_at"];

/** The feedback fields used in AI data operations. */
const FEEDBACK_FIELDS: &[&str] = &[
    "session_id",
    "session_ended_at",
    "game_name",
    "track_name",
    "layout_name",
    "car_name",
    "car_class",
    "feedback_type",
    "message",
    "corner",
    "severity",
    "confidence",
    "estimated_time_loss_ms",
    "evidence",
    "supporting_lap_ids",
    "track_position_start",
    "track_position_end",
];

/** The numeric fields of the feedback dataset used in AI data operations. */
const FEEDBACK_NUMERIC: &[&str] = &[
    "confidence",
    "estimated_time_loss_ms",
    "track_position_start",
    "track_position_end",
];

/** The time-related fields of the feedback dataset used in AI data operations. */
const FEEDBACK_TIMES: &[&str] = &["session_ended_at"];

/** The fields of the setup dataset used in AI data operations. */
const SETUP_FIELDS: &[&str] = &[
    "setup_id",
    "name",
    "game_id",
    "game_name",
    "track_id",
    "track_name",
    "car_id",
    "car_name",
    "car_class",
    "conditions",
    "created_at",
    "last_updated_at",
    "is_synced",
    "is_public",
];

/** The numeric fields of the setup dataset used in AI data operations. */
const SETUP_NUMERIC: &[&str] = &["is_synced", "is_public"];

/** The time-related fields of the setup dataset used in AI data operations. */
const SETUP_TIMES: &[&str] = &["created_at", "last_updated_at"];

/** The fields of the setup value dataset used in AI data operations. */
const SETUP_VALUE_FIELDS: &[&str] = &[
    "setup_id",
    "setup_name",
    "game_name",
    "track_name",
    "car_name",
    "category",
    "key",
    "value",
    "additional_value",
    "unit",
];

/** The numeric fields of the setup value dataset used in AI data operations. */
const SETUP_VALUE_NUMERIC: &[&str] = &["value"];

/** The time-related fields of the setup value dataset used in AI data operations. */
const SETUP_VALUE_TIMES: &[&str] = &[];

/** The fields of the training plan dataset used in AI data operations. */
const PLAN_FIELDS: &[&str] = &[
    "plan_id",
    "game_id",
    "game_name",
    "car_class",
    "focus_metric_id",
    "baseline_score",
    "final_score",
    "result_seen",
    "name",
    "description",
    "status",
    "created_at",
    "last_updated_at",
    "started_at",
    "ended_at",
    "ai_status",
];

/** The numeric fields of the training plan dataset used in AI data operations. */
const PLAN_NUMERIC: &[&str] = &["baseline_score", "final_score", "result_seen"];

/** The time-related fields of the training plan dataset used in AI data operations. */
const PLAN_TIMES: &[&str] = &["created_at", "last_updated_at", "started_at", "ended_at"];

/** The fields of the training week dataset used in AI data operations. */
const WEEK_FIELDS: &[&str] = &[
    "week_id",
    "plan_id",
    "week_number",
    "name",
    "description",
    "objective",
    "status",
    "scheduled_start_date",
    "scheduled_end_date",
    "last_updated_at",
    "started_at",
    "ended_at",
];

/** The numeric fields of the training week dataset used in AI data operations. */
const WEEK_NUMERIC: &[&str] = &["week_number"];

/** The time-related fields of the training week dataset used in AI data operations. */
const WEEK_TIMES: &[&str] = &[
    "scheduled_start_date",
    "scheduled_end_date",
    "last_updated_at",
    "started_at",
    "ended_at",
];

/** The fields of the workout dataset used in AI data operations. */
const WORKOUT_FIELDS: &[&str] = &[
    "workout_id",
    "week_id",
    "plan_id",
    "order_number",
    "name",
    "instructions",
    "success_criteria",
    "duration_minutes",
    "layout_id",
    "track_name",
    "layout_name",
    "status",
    "last_updated_at",
    "started_at",
    "ended_at",
];

/** The numeric fields of the workout dataset used in AI data operations. */
const WORKOUT_NUMERIC: &[&str] = &["order_number", "duration_minutes"];

/** The time-related fields of the workout dataset used in AI data operations. */
const WORKOUT_TIMES: &[&str] = &["last_updated_at", "started_at", "ended_at"];

/** The fields of the daily challenge dataset used in AI data operations. */
const CHALLENGE_FIELDS: &[&str] = &[
    "challenge_id",
    "name",
    "description",
    "challenge_type",
    "layout_id",
    "track_name",
    "layout_name",
    "target_value",
    "current_value",
    "progress_percentage",
    "last_updated_at",
];

/** The numeric fields of the daily challenge dataset used in AI data operations. */
const CHALLENGE_NUMERIC: &[&str] = &["target_value", "current_value", "progress_percentage"];

/** The time-related fields of the daily challenge dataset used in AI data operations. */
const CHALLENGE_TIMES: &[&str] = &["last_updated_at"];

/** The preference fields of the user dataset used in AI data operations. */
const PREFERENCE_FIELDS: &[&str] = &[
    "name",
    "launch_on_system_startup",
    "launch_in_background_on_system_startup",
    "minimize_to_system_tray",
    "enable_sound_effects",
    "unit",
    "language",
    "theme",
    "accent_color",
    "font_size",
    "show_animations",
    "show_confidence_on_analysis",
    "auto_detect_games",
    "default_udp_port",
    "default_sampling_rate",
    "session_auto_start",
    "feedback_detail_level",
    "coaching_style",
    "training_plan_intensity",
    "enable_hardware_acceleration",
    "auto_sync_sessions",
    "session_sync_mode",
    "synced_session_visibility",
    "auto_sync_setups",
    "synced_setup_visibility",
];

/** The numeric fields of the preference dataset used in AI data operations. */
const PREFERENCE_NUMERIC: &[&str] = &[
    "launch_on_system_startup",
    "launch_in_background_on_system_startup",
    "minimize_to_system_tray",
    "enable_sound_effects",
    "font_size",
    "show_animations",
    "show_confidence_on_analysis",
    "auto_detect_games",
    "default_udp_port",
    "session_auto_start",
    "enable_hardware_acceleration",
    "auto_sync_sessions",
    "auto_sync_setups",
];

/** The time-related fields of the preference dataset used in AI data operations. */
const PREFERENCE_TIMES: &[&str] = &[];

/** The fields of the game dataset used in AI data operations. */
const GAME_FIELDS: &[&str] = &[
    "game_id",
    "name",
    "abbreviation",
    "is_auto_detected",
    "version",
];

/** The numeric fields of the game dataset used in AI data operations. */
const GAME_NUMERIC: &[&str] = &["is_auto_detected"];

/** The time-related fields of the game dataset used in AI data operations. */
const GAME_TIMES: &[&str] = &[];

/** The fields of the track layout dataset used in AI data operations. */
const LAYOUT_FIELDS: &[&str] = &[
    "layout_id",
    "track_id",
    "track_name",
    "track_abbreviation",
    "layout_name",
    "length_m",
    "turns",
    "is_clockwise",
];

/** The numeric fields of the track layout dataset used in AI data operations. */
const LAYOUT_NUMERIC: &[&str] = &["length_m", "turns", "is_clockwise"];

/** The time-related fields of the track layout dataset used in AI data operations. */
const LAYOUT_TIMES: &[&str] = &[];

/** The fields of the car dataset used in AI data operations. */
const CAR_FIELDS: &[&str] = &["car_id", "name", "car_class"];

/** The numeric fields of the car dataset used in AI data operations. */
const CAR_NUMERIC: &[&str] = &[];

/** The time-related fields of the car dataset used in AI data operations. */
const CAR_TIMES: &[&str] = &[];

// The SQL queries for every database table
const SESSION_SQL: &str = r#"SELECT s.id session_id,s.status,s.session_type,s.is_online,s.started_at,s.ended_at,s.length duration_ms,s.conditions,s.average_temperature average_air_temperature_c,s.game_id,g.name game_name,g.abbreviation game_abbreviation,s.layout_id,t.name track_name,tl.name layout_name,s.car_id,c.name car_name,c.class car_class,COUNT(l.id) total_lap_count,SUM(CASE WHEN l.is_valid=1 AND l.lap_time>0 THEN 1 ELSE 0 END) valid_lap_count,MIN(CASE WHEN l.is_valid=1 AND l.lap_time>0 THEN l.lap_time END) best_lap_time_ms,AVG(CASE WHEN l.is_valid=1 AND l.lap_time>0 THEN l.lap_time END) average_lap_time_ms,s.analysis_status,s.analysis_generated_at,s.reference_lap_id,s.is_synced,s.server_is_public is_public,json_extract(sa.output_json,'$.session_summary') ai_session_summary,json_extract(sa.output_json,'$.main_strengths') ai_main_strengths,json_extract(sa.output_json,'$.main_weaknesses') ai_main_weaknesses,json_extract(sa.output_json,'$.prioritized_actions') ai_prioritized_actions FROM sessions s JOIN games g ON g.id=s.game_id JOIN track_layouts tl ON tl.id=s.layout_id JOIN tracks t ON t.id=tl.track_id JOIN cars c ON c.id=s.car_id LEFT JOIN laps l ON l.session_id=s.id LEFT JOIN session_ai_analyses sa ON sa.session_id=s.id AND sa.status='completed' GROUP BY s.id"#;
const LAP_SQL: &str = r#"SELECT l.id lap_id,l.session_id,l.lap_number,l.lap_time lap_time_ms,l.sector1_time sector1_time_ms,l.sector2_time sector2_time_ms,l.sector3_time sector3_time_ms,l.is_valid,l.setup_id,se.name setup_name,l.track_conditions,l.weather,l.air_temperature air_temperature_c,l.track_temperature track_temperature_c,l.grip_level,l.rubber_level,l.wind_speed,l.wind_direction,s.ended_at session_ended_at,s.game_id,g.name game_name,s.layout_id,t.name track_name,tl.name layout_name,s.car_id,c.name car_name,c.class car_class FROM laps l JOIN sessions s ON s.id=l.session_id JOIN games g ON g.id=s.game_id JOIN track_layouts tl ON tl.id=s.layout_id JOIN tracks t ON t.id=tl.track_id JOIN cars c ON c.id=s.car_id LEFT JOIN setups se ON se.id=l.setup_id"#;
const METRIC_SQL: &str = r#"SELECT s.id session_id,s.ended_at session_ended_at,g.name game_name,t.name track_name,tl.name layout_name,c.name car_name,c.class car_class,json_extract(m.value,'$.metrics_type') metric_type,json_extract(m.value,'$.value') score,json_extract(m.value,'$.raw_value') raw_value,json_extract(m.value,'$.unit') unit,json_extract(m.value,'$.confidence') confidence,json_extract(m.value,'$.sample_count') sample_count FROM sessions s JOIN games g ON g.id=s.game_id JOIN track_layouts tl ON tl.id=s.layout_id JOIN tracks t ON t.id=tl.track_id JOIN cars c ON c.id=s.car_id JOIN json_each(s.analysis_metrics) m"#;
const FEEDBACK_SQL: &str = r#"SELECT s.id session_id,s.ended_at session_ended_at,g.name game_name,t.name track_name,tl.name layout_name,c.name car_name,c.class car_class,json_extract(f.value,'$.feedback_type') feedback_type,json_extract(f.value,'$.message') message,json_extract(f.value,'$.corner') corner,json_extract(f.value,'$.severity') severity,json_extract(f.value,'$.confidence') confidence,json_extract(f.value,'$.estimated_time_loss') estimated_time_loss_ms,json_extract(f.value,'$.evidence') evidence,json_extract(f.value,'$.supporting_lap_ids') supporting_lap_ids,json_extract(f.value,'$.track_position_start') track_position_start,json_extract(f.value,'$.track_position_end') track_position_end FROM sessions s JOIN games g ON g.id=s.game_id JOIN track_layouts tl ON tl.id=s.layout_id JOIN tracks t ON t.id=tl.track_id JOIN cars c ON c.id=s.car_id JOIN json_each(s.analysis_feedback) f"#;
const SETUP_SQL: &str = r#"SELECT s.id setup_id,s.name,s.game_id,g.name game_name,s.track_id,t.name track_name,s.car_id,c.name car_name,c.class car_class,s.conditions,s.created_at,s.last_updated_at,s.is_synced,s.server_is_public is_public FROM setups s JOIN games g ON g.id=s.game_id JOIN tracks t ON t.id=s.track_id LEFT JOIN cars c ON c.id=s.car_id"#;
const SETUP_VALUE_SQL: &str = r#"SELECT v.setup_id,s.name setup_name,g.name game_name,t.name track_name,c.name car_name,v.category,v.key,v.value,v.additional_value,v.unit FROM setup_values v JOIN setups s ON s.id=v.setup_id JOIN games g ON g.id=s.game_id JOIN tracks t ON t.id=s.track_id LEFT JOIN cars c ON c.id=s.car_id"#;
const PLAN_SQL: &str = r#"SELECT p.id plan_id,p.game_id,g.name game_name,p.car_class,p.focus_metric_id,p.focus_metric_baseline_score baseline_score,p.focus_metric_final_score final_score,p.is_result_seen result_seen,COALESCE(CASE WHEN e.status='completed' THEN json_extract(e.output_json,'$.plan_name') END,p.name) name,COALESCE(CASE WHEN e.status='completed' THEN json_extract(e.output_json,'$.plan_description') END,p.description) description,p.status,p.created_at,p.last_updated_at,p.started_at,p.ended_at,e.status ai_status FROM training_plans p JOIN games g ON g.id=p.game_id LEFT JOIN training_plan_ai_enhancements e ON e.training_plan_id=p.id"#;
const WEEK_SQL: &str = r#"SELECT w.id week_id,w.training_id plan_id,w.week_number,w.name,COALESCE(json_extract(ew.value,'$.description'),w.description) description,json_extract(ew.value,'$.objective') objective,w.status,w.scheduled_start_date,w.scheduled_end_date,w.last_updated_at,w.started_at,w.ended_at FROM training_weeks w LEFT JOIN training_plan_ai_enhancements e ON e.training_plan_id=w.training_id AND e.status='completed' LEFT JOIN json_each(e.output_json,'$.weeks') ew ON json_extract(ew.value,'$.week_id')=w.id"#;
const WORKOUT_SQL: &str = r#"SELECT w.id workout_id,w.training_week_id week_id,tw.training_id plan_id,w.order_number,w.name,COALESCE(json_extract(evw.value,'$.instructions'),w.description) instructions,json_extract(evw.value,'$.success_criteria') success_criteria,w.duration duration_minutes,w.layout_id,t.name track_name,tl.name layout_name,w.status,w.last_updated_at,w.started_at,w.ended_at FROM workouts w JOIN training_weeks tw ON tw.id=w.training_week_id LEFT JOIN track_layouts tl ON tl.id=w.layout_id LEFT JOIN tracks t ON t.id=tl.track_id LEFT JOIN training_plan_ai_enhancements e ON e.training_plan_id=tw.training_id AND e.status='completed' LEFT JOIN json_each(e.output_json,'$.weeks') ew ON json_extract(ew.value,'$.week_id')=tw.id LEFT JOIN json_each(ew.value,'$.workouts') evw ON json_extract(evw.value,'$.workout_id')=w.id"#;
const CHALLENGE_SQL: &str = r#"SELECT d.id challenge_id,d.name,d.description,d.type challenge_type,d.layout_id,t.name track_name,tl.name layout_name,d.target_value,d.current_value,CASE WHEN d.target_value>0 THEN 100.0*d.current_value/d.target_value END progress_percentage,d.last_updated_at FROM daily_challenges d LEFT JOIN track_layouts tl ON tl.id=d.layout_id LEFT JOIN tracks t ON t.id=tl.track_id"#;
const PREFERENCE_SQL: &str = r#"SELECT name,launch_on_system_startup,launch_in_background_on_system_startup,minimize_to_system_tray,enable_sound_effects,unit,language,theme,accent_color,font_size,show_animations,show_confidence_on_analysis,auto_detect_games,default_udp_port,default_sampling_rate,session_auto_start,feedback_detail_level,coaching_style,training_plan_intensity,enable_hardware_acceleration,auto_sync_sessions,session_sync_mode,synced_session_visibility,auto_sync_setups,synced_setup_visibility FROM users ORDER BY created_at LIMIT 1"#;
const GAME_SQL: &str = r#"SELECT id game_id,name,abbreviation,is_auto_detected,version FROM games"#;
const LAYOUT_SQL: &str = r#"SELECT tl.id layout_id,t.id track_id,t.name track_name,t.abbreviation track_abbreviation,tl.name layout_name,tl.length length_m,tl.turns,t.is_clockwise FROM track_layouts tl JOIN tracks t ON t.id=tl.track_id"#;
const CAR_SQL: &str = r#"SELECT id car_id,name,class car_class FROM cars"#;

/**
 * Converts a selectable `ChatDataSetV2` instance into a trusted `DatasetDefinition`.
 * This can be used to get the allowed fields, or prepare queries based on the dataset definition.
 */
fn definition(dataset: ChatDatasetV2) -> DatasetDefinition {
    match dataset {
        ChatDatasetV2::Sessions => DatasetDefinition {
            id: "sessions",
            id_field: "session_id",
            fields: SESSION_FIELDS,
            numeric: SESSION_NUMERIC,
            times: SESSION_TIMES,
            default_sort: Some(("ended_at", ChatSortDirectionV2::Desc)),
            base_sql: SESSION_SQL,
        },
        ChatDatasetV2::Laps => DatasetDefinition {
            id: "laps",
            id_field: "lap_id",
            fields: LAP_FIELDS,
            numeric: LAP_NUMERIC,
            times: LAP_TIMES,
            default_sort: Some(("session_ended_at", ChatSortDirectionV2::Desc)),
            base_sql: LAP_SQL,
        },
        ChatDatasetV2::AnalysisMetrics => DatasetDefinition {
            id: "analysis_metrics",
            id_field: "session_id",
            fields: METRIC_FIELDS,
            numeric: METRIC_NUMERIC,
            times: METRIC_TIMES,
            default_sort: Some(("session_ended_at", ChatSortDirectionV2::Desc)),
            base_sql: METRIC_SQL,
        },
        ChatDatasetV2::AnalysisFeedback => DatasetDefinition {
            id: "analysis_feedback",
            id_field: "session_id",
            fields: FEEDBACK_FIELDS,
            numeric: FEEDBACK_NUMERIC,
            times: FEEDBACK_TIMES,
            default_sort: Some(("session_ended_at", ChatSortDirectionV2::Desc)),
            base_sql: FEEDBACK_SQL,
        },
        ChatDatasetV2::Setups => DatasetDefinition {
            id: "setups",
            id_field: "setup_id",
            fields: SETUP_FIELDS,
            numeric: SETUP_NUMERIC,
            times: SETUP_TIMES,
            default_sort: Some(("last_updated_at", ChatSortDirectionV2::Desc)),
            base_sql: SETUP_SQL,
        },
        ChatDatasetV2::SetupValues => DatasetDefinition {
            id: "setup_values",
            id_field: "setup_id",
            fields: SETUP_VALUE_FIELDS,
            numeric: SETUP_VALUE_NUMERIC,
            times: SETUP_VALUE_TIMES,
            default_sort: Some(("category", ChatSortDirectionV2::Asc)),
            base_sql: SETUP_VALUE_SQL,
        },
        ChatDatasetV2::TrainingPlans => DatasetDefinition {
            id: "training_plans",
            id_field: "plan_id",
            fields: PLAN_FIELDS,
            numeric: PLAN_NUMERIC,
            times: PLAN_TIMES,
            default_sort: Some(("last_updated_at", ChatSortDirectionV2::Desc)),
            base_sql: PLAN_SQL,
        },
        ChatDatasetV2::TrainingWeeks => DatasetDefinition {
            id: "training_weeks",
            id_field: "week_id",
            fields: WEEK_FIELDS,
            numeric: WEEK_NUMERIC,
            times: WEEK_TIMES,
            default_sort: Some(("scheduled_start_date", ChatSortDirectionV2::Asc)),
            base_sql: WEEK_SQL,
        },
        ChatDatasetV2::Workouts => DatasetDefinition {
            id: "workouts",
            id_field: "workout_id",
            fields: WORKOUT_FIELDS,
            numeric: WORKOUT_NUMERIC,
            times: WORKOUT_TIMES,
            default_sort: Some(("last_updated_at", ChatSortDirectionV2::Desc)),
            base_sql: WORKOUT_SQL,
        },
        ChatDatasetV2::DailyChallenges => DatasetDefinition {
            id: "daily_challenges",
            id_field: "challenge_id",
            fields: CHALLENGE_FIELDS,
            numeric: CHALLENGE_NUMERIC,
            times: CHALLENGE_TIMES,
            default_sort: Some(("last_updated_at", ChatSortDirectionV2::Desc)),
            base_sql: CHALLENGE_SQL,
        },
        ChatDatasetV2::Preferences => DatasetDefinition {
            id: "preferences",
            id_field: "name",
            fields: PREFERENCE_FIELDS,
            numeric: PREFERENCE_NUMERIC,
            times: PREFERENCE_TIMES,
            default_sort: None,
            base_sql: PREFERENCE_SQL,
        },
        ChatDatasetV2::Games => DatasetDefinition {
            id: "games",
            id_field: "game_id",
            fields: GAME_FIELDS,
            numeric: GAME_NUMERIC,
            times: GAME_TIMES,
            default_sort: Some(("name", ChatSortDirectionV2::Asc)),
            base_sql: GAME_SQL,
        },
        ChatDatasetV2::TrackLayouts => DatasetDefinition {
            id: "track_layouts",
            id_field: "layout_id",
            fields: LAYOUT_FIELDS,
            numeric: LAYOUT_NUMERIC,
            times: LAYOUT_TIMES,
            default_sort: Some(("track_name", ChatSortDirectionV2::Asc)),
            base_sql: LAYOUT_SQL,
        },
        ChatDatasetV2::Cars => DatasetDefinition {
            id: "cars",
            id_field: "car_id",
            fields: CAR_FIELDS,
            numeric: CAR_NUMERIC,
            times: CAR_TIMES,
            default_sort: Some(("name", ChatSortDirectionV2::Asc)),
            base_sql: CAR_SQL,
        },
    }
}

/** Returns fields stored as local calendar dates rather than RFC 3339 timestamps. */
fn calendar_date_fields(def: DatasetDefinition) -> &'static [&'static str] {
    match def.id {
        "training_weeks" => &["scheduled_start_date", "scheduled_end_date"],
        _ => &[],
    }
}

/** Returns fields whose SQLite text values contain JSON arrays or objects. */
fn json_fields(def: DatasetDefinition) -> &'static [&'static str] {
    match def.id {
        "sessions" => &[
            "ai_main_strengths",
            "ai_main_weaknesses",
            "ai_prioritized_actions",
        ],
        "analysis_feedback" => &["supporting_lap_ids"],
        _ => &[],
    }
}

/** Returns deterministic identity fields appended to row ordering as tie-breakers. */
fn stable_sort_fields(def: DatasetDefinition) -> Vec<&'static str> {
    match def.id {
        "analysis_metrics" => vec![def.id_field, "metric_type"],
        "analysis_feedback" => vec![
            def.id_field,
            "feedback_type",
            "corner",
            "track_position_start",
            "track_position_end",
            "message",
        ],
        "setup_values" => vec![def.id_field, "category", "key"],
        _ => vec![def.id_field],
    }
}

/**
 * Returns the catalog of fields for a given dataset.
 *
 * # Returns
 * A tuple containing:
 * - `fields`: The list of all fields in the dataset.
 * - `numeric`: The list of numeric fields in the dataset.
 * - `times`: The list of time fields in the dataset.
 */
pub(crate) fn dataset_catalog(
    dataset: ChatDatasetV2,
) -> (
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
) {
    let value = definition(dataset);
    (value.fields, value.numeric, value.times)
}

/** Returns the trusted identity field exposed by the selected dataset. */
pub(crate) fn dataset_id_field(dataset: ChatDatasetV2) -> &'static str {
    definition(dataset).id_field
}

/**
 * Executes a structured query against the specified dataset.
 *
 * # Arguments
 * - `conn`: The database connection to use for the query.
 * - `dataset`: The dataset to query.
 * - `query`: The structured query to execute.
 * - `cancellation`: A token to check for query cancellation.
 *
 * # Returns
 * The query result as a `Value` on success, or an `AiDataError` on failure.
 */
pub(crate) fn execute_structured_query(
    conn: &mut Connection,
    dataset: ChatDatasetV2,
    query: &ChatStructuredQueryV2,
    cancellation: &CancellationToken,
) -> Result<Value, AiDataError> {
    let def = definition(dataset);
    validate_query(def, query)?;
    let deadline = Instant::now() + QUERY_DEADLINE;
    let token = cancellation.clone();

    // set up the progress handler to check for cancellation or timeout
    conn.progress_handler(
        1000,
        Some(move || token.is_cancelled() || Instant::now() >= deadline),
    )
    .map_err(AiDataError::database)?;
    let started = Instant::now();
    let result: Result<Value, AiDataError> = (|| {
        let transaction = conn.transaction().map_err(AiDataError::database)?;
        let value = execute_inner(&transaction, def, query)?;
        transaction.commit().map_err(AiDataError::database)?;
        Ok(value)
    })();

    // remove the progress handler after query execution
    let _ = conn.progress_handler(0, None::<fn() -> bool>);
    let mode = match query {
        ChatStructuredQueryV2::Rows { .. } => "rows",
        ChatStructuredQueryV2::Aggregate { .. } => "aggregate",
        ChatStructuredQueryV2::Compare { .. } => "compare",
    };
    let row_count = result
        .as_ref()
        .ok()
        .and_then(|value| value.pointer("/meta/returned"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let truncated = result
        .as_ref()
        .ok()
        .and_then(|value| value.pointer("/meta/truncated"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let error_category = result
        .as_ref()
        .err()
        .map(|error| error.code)
        .unwrap_or("none");
    tracing::info!(
        dataset = def.id,
        mode,
        elapsed_ms = started.elapsed().as_millis(),
        row_count,
        truncated,
        error_category,
        "AI data query completed"
    );

    result.map_err(|error| {
        if cancellation.is_cancelled() {
            AiDataError::invalid("cancelled", "The data query was cancelled.")
        } else if error.internal && started.elapsed() >= QUERY_DEADLINE {
            AiDataError::invalid("query_timeout", "The data query exceeded its time limit.")
        } else {
            error
        }
    })
}

/**
 * Validates the given structured query against the dataset definition.
 * Ensures that the query respects limits and that all referenced fields are valid.
 *
 * # Returns
 * `Ok(())` if the query is valid, or an `AiDataError` if the query is invalid.
 */
fn validate_query(
    def: DatasetDefinition,
    query: &ChatStructuredQueryV2,
) -> Result<(), AiDataError> {
    match query {
        ChatStructuredQueryV2::Rows {
            fields,
            filters,
            date_range,
            sort,
            limit,
            offset,
        } => {
            if fields.is_empty()
                || fields.len() > 12
                || sort.len() > 2
                || *limit == 0
                || *limit > 50
                || *offset > 1000
            {
                return Err(AiDataError::invalid(
                    "invalid_query_limits",
                    "The row query exceeds its bounded limits.",
                ));
            }
            validate_fields(def, fields)?;
            validate_filters(def, filters)?;
            validate_date_range(def, date_range)?;
            validate_fields(
                def,
                &sort
                    .iter()
                    .map(|item| item.field.clone())
                    .collect::<Vec<_>>(),
            )?;
        }
        ChatStructuredQueryV2::Aggregate {
            metrics,
            filters,
            date_range,
            group_by,
            time_field,
            time_bucket,
            sort,
            limit,
        } => {
            if metrics.is_empty()
                || metrics.len() > 6
                || group_by.len() > 2
                || sort.len() > 2
                || *limit == 0
                || *limit > 50
            {
                return Err(AiDataError::invalid(
                    "invalid_query_limits",
                    "The aggregate query exceeds its bounded limits.",
                ));
            }
            validate_fields(def, group_by)?;
            validate_filters(def, filters)?;
            validate_date_range(def, date_range)?;
            if time_field.is_some() != time_bucket.is_some() {
                return Err(AiDataError::invalid(
                    "invalid_time_bucket",
                    "time_field and time_bucket must be provided together.",
                ));
            }
            if let Some(field) = time_field {
                if !def.times.contains(&field.as_str()) {
                    return Err(AiDataError::invalid(
                        "invalid_time_field",
                        format!(
                            "Time field {} is invalid. Allowed time fields: {}.",
                            field,
                            def.times.join(", ")
                        ),
                    ));
                }
            }
            for metric in metrics {
                if metric.field == "*" {
                    if !matches!(metric.operation, ChatMetricOperationV2::Count) {
                        return Err(AiDataError::invalid(
                            "invalid_metric",
                            "Only count may use the '*' field.",
                        ));
                    }
                } else {
                    validate_fields(def, std::slice::from_ref(&metric.field))?;
                    if !matches!(
                        metric.operation,
                        ChatMetricOperationV2::Count | ChatMetricOperationV2::CountDistinct
                    ) && !def.numeric.contains(&metric.field.as_str())
                    {
                        return Err(AiDataError::invalid(
                            "invalid_metric",
                            format!(
                                "Metric field '{}' must be numeric. Allowed numeric fields: {}.",
                                metric.field,
                                def.numeric.join(", ")
                            ),
                        ));
                    }
                }
            }
            let mut sortable = group_by.clone();
            if time_bucket.is_some() {
                sortable.push("time_bucket".into());
            }
            sortable.extend(metrics.iter().map(metric_name));
            for metric in metrics
                .iter()
                .filter(|metric| matches!(metric.operation, ChatMetricOperationV2::Stddev))
            {
                sortable.push(format!("variation_{}_percentage", metric.field));
                sortable.push(format!("consistency_{}_score", metric.field));
            }
            if let Some(value) = sort.iter().find(|value| !sortable.contains(&value.field)) {
                return Err(AiDataError::invalid(
                    "invalid_sort_field",
                    format!(
                        "Aggregate sort field '{}' is unavailable. Allowed fields: {}.",
                        value.field,
                        sortable.join(", ")
                    ),
                ));
            }
        }
        ChatStructuredQueryV2::Compare { ids, fields } => {
            if ids.len() != 2 || ids[0] == ids[1] || fields.is_empty() || fields.len() > 12 {
                return Err(AiDataError::invalid(
                    "invalid_comparison",
                    "Comparison requires two unique IDs and one to twelve fields.",
                ));
            }
            validate_fields(def, fields)?;
        }
    }

    Ok(())
}

/** Validates an evaluation query with the same dataset rules used at runtime. */
#[cfg(feature = "thesis-eval")]
pub(crate) fn validate_evaluation_query(
    dataset: ChatDatasetV2,
    query: &ChatStructuredQueryV2,
) -> Result<(), String> {
    validate_query(definition(dataset), query)
        .map_err(|error| format!("{}: {}", error.code, error.message))
}

/** Validates that the specified fields exist in the dataset definition. */
fn validate_fields(def: DatasetDefinition, values: &[String]) -> Result<(), AiDataError> {
    if let Some(value) = values
        .iter()
        .find(|value| !def.fields.contains(&value.as_str()))
    {
        return Err(AiDataError::invalid(
            "invalid_field",
            format!(
                "Field '{value}' is unavailable for {}. Allowed fields: {}.",
                def.id,
                def.fields.join(", ")
            ),
        ));
    }

    Ok(())
}

/** Validates the filters for the given dataset definition. */
fn validate_filters(def: DatasetDefinition, filters: &[ChatFilterV2]) -> Result<(), AiDataError> {
    if filters.len() > 8 {
        return Err(AiDataError::invalid(
            "too_many_filters",
            "At most eight filters are allowed.",
        ));
    }
    validate_fields(
        def,
        &filters
            .iter()
            .map(|item| item.field.clone())
            .collect::<Vec<_>>(),
    )
}

/** Validates the date range for the given dataset definition. */
fn validate_date_range(
    def: DatasetDefinition,
    range: &Option<ChatDateRangeV2>,
) -> Result<(), AiDataError> {
    if let Some(range) = range {
        if !def.times.contains(&range.field.as_str()) {
            return Err(AiDataError::invalid(
                "invalid_time_field",
                format!("Allowed time fields: {}.", def.times.join(", ")),
            ));
        }
    }

    Ok(())
}

/** Executes the given structured query against the dataset definition.
 *
 * # Returns
 * The query result as a `Value` if successful, or an `AiDataError` if the execution fails.
 */
fn execute_inner(
    conn: &Connection,
    def: DatasetDefinition,
    query: &ChatStructuredQueryV2,
) -> Result<Value, AiDataError> {
    match query {
        ChatStructuredQueryV2::Rows {
            fields,
            filters,
            date_range,
            sort,
            limit,
            offset,
        } => execute_rows(
            conn, def, fields, filters, date_range, sort, *limit, *offset,
        ),
        ChatStructuredQueryV2::Aggregate {
            metrics,
            filters,
            date_range,
            group_by,
            time_field,
            time_bucket,
            sort,
            limit,
        } => execute_aggregate(
            conn,
            def,
            metrics,
            filters,
            date_range,
            group_by,
            time_field.as_deref(),
            time_bucket.as_ref(),
            sort,
            *limit,
        ),
        ChatStructuredQueryV2::Compare { ids, fields } => execute_compare(conn, def, ids, fields),
    }
}

/**
 * Executes a rows query against the dataset definition.
 *
 * # Returns
 * The query result as a `Value` if successful, or an `AiDataError` if the execution fails.
 */
fn execute_rows(
    conn: &Connection,
    def: DatasetDefinition,
    fields: &[String],
    filters: &[ChatFilterV2],
    date_range: &Option<ChatDateRangeV2>,
    sort: &[ChatSortV2],
    limit: u32,
    offset: u32,
) -> Result<Value, AiDataError> {
    let mut params = Vec::new();
    let where_sql = build_where(def, filters, date_range, &mut params)?;
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM ({}) data{}", def.base_sql, where_sql),
            params_from_iter(params.iter()),
            |row| row.get(0),
        )
        .map_err(AiDataError::database)?;
    let effective_sort = effective_sort(sort, def);
    let order = build_order_from_effective(&effective_sort);
    let sql = format!(
        "SELECT {} FROM ({}) data{}{} LIMIT ? OFFSET ?",
        quoted_fields(fields),
        def.base_sql,
        where_sql,
        order
    );
    params.push(SqlValue::Integer(i64::from(limit)));
    params.push(SqlValue::Integer(i64::from(offset)));
    let rows = select_json_rows(conn, &sql, &params, fields, json_fields(def))?;
    let returned = rows.len();
    let truncated = offset as i64 + (returned as i64) < total;

    Ok(json!({
        "dataset":def.id,
        "mode":"rows",
        "rows":rows,
        "meta":{
            "total_matches":total,
            "returned":returned,
            "limit":limit,
            "offset":offset,
            "sort":effective_sort,
            "truncated":truncated,
            "next_offset":truncated.then_some(offset + returned as u32),
            "timezone":Local::now().offset().to_string()
        }
    }))
}

/**
 * Executes a compare query against the dataset definition.
 *
 * # Returns
 * The query result as a `Value` if successful, or an `AiDataError` if the execution fails.
 */
fn execute_compare(
    conn: &Connection,
    def: DatasetDefinition,
    ids: &[String],
    fields: &[String],
) -> Result<Value, AiDataError> {
    let key_fields = comparison_key_fields(def);
    let mut selected = vec![def.id_field.to_string()];
    for field in key_fields.iter().map(|field| (*field).to_string()) {
        if !selected.contains(&field) {
            selected.push(field);
        }
    }
    for field in fields {
        if !selected.contains(field) {
            selected.push(field.clone());
        }
    }

    let sql = format!(
        "SELECT {} FROM ({}) data WHERE \"{}\" IN (?, ?)",
        quoted_fields(&selected),
        def.base_sql,
        def.id_field
    );
    let params = vec![
        SqlValue::Text(ids[0].clone()),
        SqlValue::Text(ids[1].clone()),
    ];
    let rows = select_json_rows(conn, &sql, &params, &selected, json_fields(def))?;
    let first = rows
        .iter()
        .filter(|row| row.get(def.id_field).and_then(Value::as_str) == Some(ids[0].as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let second = rows
        .iter()
        .filter(|row| row.get(def.id_field).and_then(Value::as_str) == Some(ids[1].as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if first.is_empty() || second.is_empty() {
        return Err(AiDataError::invalid(
            "record_not_found",
            "Both comparison records must exist.",
        ));
    }

    if !key_fields.is_empty() {
        return execute_multirow_compare(def, ids, fields, key_fields, first, second);
    }

    if first.len() != 1 || second.len() != 1 {
        return Err(AiDataError::invalid(
            "ambiguous_comparison",
            "Each comparison ID must resolve to exactly one record.",
        ));
    }

    let ordered = vec![first[0].clone(), second[0].clone()];
    let mut deltas = Map::new();
    for field in fields {
        if def.numeric.contains(&field.as_str()) {
            if let (Some(a), Some(b)) = (
                ordered[0].get(field).and_then(Value::as_f64),
                ordered[1].get(field).and_then(Value::as_f64),
            ) {
                deltas.insert(field.clone(), json!(round_three(b - a)));
            }
        }
    }

    Ok(json!({
        "dataset":def.id,
        "mode":"compare",
        "records":ordered,
        "delta_second_minus_first":deltas,
        "meta":{
            "returned":2,
            "truncated":false,
            "timezone":Local::now().offset().to_string()
        }
    }))
}

/** Returns the key fields used for comparison for the given dataset definition. */
fn comparison_key_fields(def: DatasetDefinition) -> &'static [&'static str] {
    match def.id {
        "analysis_metrics" => &["metric_type"],
        "analysis_feedback" => &["feedback_type", "corner"],
        "setup_values" => &["category", "key"],
        _ => &[],
    }
}

/**
 * Executes a comparison between multiple rows of two datasets based on the specified key fields.
 *
 * # Returns
 * The query result as a `Value` if successful, or an `AiDataError` if the execution fails.
 */
fn execute_multirow_compare(
    def: DatasetDefinition,
    ids: &[String],
    fields: &[String],
    key_fields: &[&str],
    first: Vec<Value>,
    second: Vec<Value>,
) -> Result<Value, AiDataError> {
    let allow_duplicate_keys = def.id == "analysis_feedback";
    let first_item_count = first.len();
    let second_item_count = second.len();
    let first_by_key = rows_by_comparison_key(&first, key_fields, allow_duplicate_keys)?;
    let second_by_key = rows_by_comparison_key(&second, key_fields, allow_duplicate_keys)?;
    let mut deltas = Vec::new();
    for (key, first_rows) in &first_by_key {
        let Some(second_rows) = second_by_key.get(key) else {
            continue;
        };

        let mut values = Map::new();
        for field in fields {
            if def.numeric.contains(&field.as_str()) {
                if let (Some(a), Some(b)) = (
                    average_of_field(first_rows, field),
                    average_of_field(second_rows, field),
                ) {
                    values.insert(field.clone(), json!(round_three(b - a)));
                }
            }
        }
        if !values.is_empty() {
            let first_row = first_rows[0];
            let key_value = key_fields
                .iter()
                .map(|field| {
                    (
                        (*field).to_string(),
                        first_row.get(*field).cloned().unwrap_or(Value::Null),
                    )
                })
                .collect::<Map<_, _>>();
            deltas.push(json!({
                "key":key_value,
                "values":values,
                "aggregation":if first_rows.len() == 1 && second_rows.len() == 1 {
                    "direct"
                } else {
                    "average"
                },
                "first_item_count":first_rows.len(),
                "second_item_count":second_rows.len()
            }));
        }
    }

    // drop the maps to end borrowing of first and second rows
    drop(first_by_key);
    drop(second_by_key);

    let records = [(&ids[0], first), (&ids[1], second)]
        .into_iter()
        .map(|(id, items)| {
            let mut record = Map::new();
            record.insert(def.id_field.to_string(), Value::String(id.clone()));
            record.insert("items".into(), Value::Array(items));
            Value::Object(record)
        })
        .collect::<Vec<_>>();

    Ok(json!({
        "dataset":def.id,
        "mode":"compare",
        "records":records,
        "delta_second_minus_first":deltas,
        "meta":{
            "returned":2,
            "first_item_count":first_item_count,
            "second_item_count":second_item_count,
            "truncated":false,
            "timezone":Local::now().offset().to_string()
        }
    }))
}

/**
 * Returns rows grouped by their serialized comparison key.
 *
 * The keys of the map are the serialized comparison keys derived from the specified key fields of each row,
 * and the values are references to the corresponding rows. Duplicate keys are accepted only when explicitly
 * requested for datasets that define aggregate comparison semantics.
 */
fn rows_by_comparison_key<'a>(
    rows: &'a [Value],
    key_fields: &[&str],
    allow_duplicate_keys: bool,
) -> Result<BTreeMap<String, Vec<&'a Value>>, AiDataError> {
    let mut values = BTreeMap::new();
    for row in rows {
        let key = key_fields
            .iter()
            .map(|field| row.get(*field).cloned().unwrap_or(Value::Null))
            .collect::<Vec<_>>();
        let serialized = serde_json::to_string(&key).unwrap_or_default();
        let matching = values.entry(serialized).or_insert_with(Vec::new);
        if !allow_duplicate_keys && !matching.is_empty() {
            return Err(AiDataError::invalid(
                "ambiguous_comparison",
                format!(
                    "The comparison contains duplicate keys. Required key fields: {}.",
                    key_fields.join(", ")
                ),
            ));
        }
        matching.push(row);
    }

    Ok(values)
}

/** Returns the average numeric value of the given field across the supplied comparison rows. */
fn average_of_field(rows: &[&Value], field: &str) -> Option<f64> {
    let values = rows
        .iter()
        .filter_map(|row| row.get(field).and_then(Value::as_f64))
        .collect::<Vec<_>>();
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/**
 * Executes an aggregate query on the specified dataset based on the specified metrics, filters and grouping criteria.
 *
 * # Returns
 * The query result as a `Value` if successful, or an `AiDataError` if the execution fails.
 */
fn execute_aggregate(
    conn: &Connection,
    def: DatasetDefinition,
    metrics: &[ChatMetricV2],
    filters: &[ChatFilterV2],
    date_range: &Option<ChatDateRangeV2>,
    group_by: &[String],
    time_field: Option<&str>,
    time_bucket: Option<&ChatTimeBucketV2>,
    sort: &[ChatSortV2],
    limit: u32,
) -> Result<Value, AiDataError> {
    let mut selected = group_by.to_vec();
    if let Some(field) = time_field {
        if !selected.iter().any(|value| value == field) {
            selected.push(field.to_string());
        }
    }
    for metric in metrics {
        if metric.field != "*" && !selected.iter().any(|value| value == &metric.field) {
            selected.push(metric.field.clone());
        }
    }
    if selected.is_empty() {
        selected.push(def.id_field.to_string());
    }

    // number of metrics being aggregated, at least 1
    let scalar_width = metrics.len().max(1);
    let row_scan_limit = MAX_SCAN_VALUES / scalar_width;
    let mut params = Vec::new();
    let where_sql = build_where(def, filters, date_range, &mut params)?;
    let sql = format!(
        "SELECT {} FROM ({}) data{} LIMIT {}",
        quoted_fields(&selected),
        def.base_sql,
        where_sql,
        row_scan_limit + 1
    );
    let rows = select_json_rows(conn, &sql, &params, &selected, json_fields(def))?;
    if rows.len() > row_scan_limit {
        return Err(AiDataError::invalid(
            "scan_limit_exceeded",
            "The aggregate matched more than 100000 values. Narrow the filters or date range.",
        ));
    }

    let scanned = rows.len() * scalar_width;
    let mut groups: BTreeMap<String, (Map<String, Value>, Vec<Vec<Value>>)> = BTreeMap::new();
    for row in rows {
        let mut labels = Map::new();
        for field in group_by {
            labels.insert(
                field.clone(),
                row.get(field).cloned().unwrap_or(Value::Null),
            );
        }
        if let (Some(field), Some(bucket)) = (time_field, time_bucket) {
            labels.insert(
                "time_bucket".to_string(),
                bucket_time(row.get(field), bucket),
            );
        }
        let key = serde_json::to_string(&labels).unwrap_or_default();
        let entry = groups
            .entry(key)
            .or_insert_with(|| (labels, vec![Vec::new(); metrics.len()]));
        // append the metric values: true for "*" metrics, the actual value for other metrics
        for (index, metric) in metrics.iter().enumerate() {
            entry.1[index].push(if metric.field == "*" {
                Value::Bool(true)
            } else {
                row.get(&metric.field).cloned().unwrap_or(Value::Null)
            });
        }
    }

    if groups.is_empty() && group_by.is_empty() && time_bucket.is_none() {
        groups.insert("{}".into(), (Map::new(), vec![Vec::new(); metrics.len()]));
    }

    let mut output = groups
        .into_values()
        .map(|(mut labels, values)| {
            for (metric, values) in metrics.iter().zip(values) {
                labels.insert(
                    metric_name(metric),
                    aggregate_value(&metric.operation, &values),
                );
                if matches!(metric.operation, ChatMetricOperationV2::Stddev) && metric.field != "*"
                {
                    let numbers = values.iter().filter_map(Value::as_f64).collect::<Vec<_>>();
                    let statistics = numeric_statistics(&numbers);
                    labels.insert(
                        format!("variation_{}_percentage", metric.field),
                        statistics
                            .and_then(|value| value.variation_percentage)
                            .map(Value::from)
                            .unwrap_or(Value::Null),
                    );
                    labels.insert(
                        format!("consistency_{}_score", metric.field),
                        statistics
                            .and_then(|value| value.consistency_score)
                            .map(Value::from)
                            .unwrap_or(Value::Null),
                    );
                }
            }

            Value::Object(labels)
        })
        .collect::<Vec<_>>();
    sort_json_rows(&mut output, sort);
    let total_groups = output.len();
    output.truncate(limit as usize);

    Ok(json!({
        "dataset":def.id,
        "mode":"aggregate",
        "groups":output,
        "meta":{
            "scanned_values":scanned,
            "total_groups":total_groups,
            "returned":output.len(),
            "truncated":total_groups>output.len(),
            "timezone":Local::now().offset().to_string()
        }
    }))
}

/**
 * Builds the SQL WHERE clause based on the provided filters and date range.
 *
 * # Returns
 * The SQL WHERE clause as a string if successful, or an `AiDataError` if any filter is invalid.
 */
fn build_where(
    def: DatasetDefinition,
    filters: &[ChatFilterV2],
    date_range: &Option<ChatDateRangeV2>,
    params: &mut Vec<SqlValue>,
) -> Result<String, AiDataError> {
    let mut clauses = Vec::new();
    for filter in filters {
        let field = format!("\"{}\"", filter.field);
        match filter.operator {
            ChatFilterOperatorV2::IsNull => clauses.push(format!("{field} IS NULL")),
            ChatFilterOperatorV2::IsNotNull => clauses.push(format!("{field} IS NOT NULL")),
            ChatFilterOperatorV2::In | ChatFilterOperatorV2::NotIn => {
                let values = filter.value.as_array().ok_or_else(|| {
                    AiDataError::invalid(
                        "invalid_filter",
                        "The in/not_in operator requires an array value.",
                    )
                })?;
                if values.is_empty() || values.len() > 50 {
                    return Err(AiDataError::invalid(
                        "invalid_filter",
                        "Filter arrays must contain one to fifty values.",
                    ));
                }
                let placeholders = vec!["?"; values.len()].join(",");
                clauses.push(format!(
                    "{field} {} ({placeholders})",
                    if matches!(filter.operator, ChatFilterOperatorV2::In) {
                        "IN"
                    } else {
                        "NOT IN"
                    }
                ));
                for value in values {
                    params.push(json_to_sql_value(value)?);
                }
            }
            ChatFilterOperatorV2::Between => {
                let values = filter
                    .value
                    .as_array()
                    .filter(|v| v.len() == 2)
                    .ok_or_else(|| {
                        AiDataError::invalid(
                            "invalid_filter",
                            "The between operator requires exactly two values.",
                        )
                    })?;
                clauses.push(format!("{field} BETWEEN ? AND ?"));
                params.push(json_to_sql_value(&values[0])?);
                params.push(json_to_sql_value(&values[1])?);
            }
            ChatFilterOperatorV2::Contains => {
                let value = filter.value.as_str().ok_or_else(|| {
                    AiDataError::invalid(
                        "invalid_filter",
                        "The contains operator requires a text value.",
                    )
                })?;
                clauses.push(format!("{field} LIKE ? ESCAPE '\\'"));
                params.push(SqlValue::Text(format!(
                    "%{}%",
                    value
                        .replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                )));
            }
            _ => {
                let operator = match filter.operator {
                    ChatFilterOperatorV2::Eq => "=",
                    ChatFilterOperatorV2::NotEq => "!=",
                    ChatFilterOperatorV2::Gt => ">",
                    ChatFilterOperatorV2::Gte => ">=",
                    ChatFilterOperatorV2::Lt => "<",
                    ChatFilterOperatorV2::Lte => "<=",
                    _ => unreachable!(),
                };
                clauses.push(format!("{field} {operator} ?"));
                params.push(json_to_sql_value(&filter.value)?);
            }
        }
    }
    if let Some(range) = date_range {
        let (start, end) = resolve_date_range(
            range,
            calendar_date_fields(def).contains(&range.field.as_str()),
        )?;
        clauses.push(format!(
            "\"{}\" >= ? AND \"{}\" < ?",
            range.field, range.field
        ));
        params.push(SqlValue::Text(start));
        params.push(SqlValue::Text(end));
    }

    Ok(if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    })
}

/** Returns the half-open local calendar dates for the specified date range. */
fn resolve_local_date_range(
    range: &ChatDateRangeV2,
    today: NaiveDate,
) -> Result<(NaiveDate, NaiveDate), AiDataError> {
    let amount = range.amount.unwrap_or(1).clamp(1, 120);
    let monday = today - Days::new(today.weekday().num_days_from_monday() as u64);
    let month_start = today.with_day(1).unwrap();
    let (start, end) = match range.preset {
        ChatDatePresetV2::Today => (today, today + Days::new(1)),
        ChatDatePresetV2::Yesterday => (today - Days::new(1), today),
        ChatDatePresetV2::ThisWeek => (monday, monday + Days::new(7)),
        ChatDatePresetV2::LastWeek => (monday - Days::new(7), monday),
        ChatDatePresetV2::ThisMonth => (
            month_start,
            month_start
                .checked_add_months(Months::new(1))
                .ok_or_else(|| {
                    AiDataError::invalid(
                        "invalid_date_range",
                        "The current month boundary is outside the supported date range.",
                    )
                })?,
        ),
        ChatDatePresetV2::LastMonth => {
            let start = month_start.checked_sub_months(Months::new(1)).unwrap();
            (start, month_start)
        }
        ChatDatePresetV2::LastNDays => (
            today - Days::new(u64::from(amount.saturating_sub(1))),
            today + Days::new(1),
        ),
        ChatDatePresetV2::LastNWeeks => (
            today - Days::new(u64::from(amount) * 7 - 1),
            today + Days::new(1),
        ),
        ChatDatePresetV2::LastNMonths => (
            today
                .checked_sub_months(Months::new(amount))
                .unwrap_or(today),
            today + Days::new(1),
        ),
        ChatDatePresetV2::Explicit => {
            let start =
                NaiveDate::parse_from_str(range.start_date.as_deref().unwrap_or(""), "%Y-%m-%d")
                    .map_err(|_| {
                        AiDataError::invalid(
                            "invalid_date_range",
                            "Explicit start_date must use YYYY-MM-DD.",
                        )
                    })?;
            let end =
                NaiveDate::parse_from_str(range.end_date.as_deref().unwrap_or(""), "%Y-%m-%d")
                    .map_err(|_| {
                        AiDataError::invalid(
                            "invalid_date_range",
                            "Explicit end_date must use YYYY-MM-DD.",
                        )
                    })?
                    + Days::new(1);
            if start >= end {
                return Err(AiDataError::invalid(
                    "invalid_date_range",
                    "start_date must not be after end_date.",
                ));
            }
            (start, end)
        }
    };

    Ok((start, end))
}

/**
 * Returns date-only or UTC timestamp boundaries for the specified local date range.
 *
 * # Arguments
 * - `range` - The local date range to resolve.
 * - `calendar_dates` - Indicates whether to return date-only strings (true) or UTC timestamps (false).
 *
 * # Returns
 * A tuple containing the start and end boundaries as strings.
 */
fn resolve_date_range(
    range: &ChatDateRangeV2,
    calendar_dates: bool,
) -> Result<(String, String), AiDataError> {
    let (start, end) = resolve_local_date_range(range, Local::now().date_naive())?;
    if calendar_dates {
        return Ok((start.to_string(), end.to_string()));
    }

    Ok((local_midnight_utc(start)?, local_midnight_utc(end)?))
}

/**
 * Converts a local midnight date to a UTC timestamp in RFC 3339 format.
 *
 * # Example
 * 2026-11-13 00:00:00 +02:00 -> 2026-11-12T22:00:00 +00:00
 */
fn local_midnight_utc(date: NaiveDate) -> Result<String, AiDataError> {
    let local = Local
        .from_local_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
        .earliest()
        .ok_or_else(|| {
            AiDataError::invalid(
                "invalid_local_time",
                "The local calendar boundary does not exist.",
            )
        })?;

    Ok(local.with_timezone(&Utc).to_rfc3339())
}

/** Return the given fields as a comma-separated string with each field quoted. */
fn quoted_fields(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(",")
}

/** Returns the exact ordering used by a row query, including stable tie-breakers. */
fn effective_sort(sort: &[ChatSortV2], def: DatasetDefinition) -> Vec<ChatSortV2> {
    let mut values = if sort.is_empty() {
        def.default_sort
            .map(|(field, direction)| {
                vec![ChatSortV2 {
                    field: field.to_string(),
                    direction,
                }]
            })
            .unwrap_or_default()
    } else {
        sort.to_vec()
    };

    for field in stable_sort_fields(def) {
        if !values.iter().any(|value| value.field == field) {
            values.push(ChatSortV2 {
                field: field.to_string(),
                direction: ChatSortDirectionV2::Asc,
            });
        }
    }

    values
}

/** Builds an SQL ORDER BY clause from an already resolved effective ordering. */
fn build_order_from_effective(values: &[ChatSortV2]) -> String {
    if values.is_empty() {
        String::new()
    } else {
        format!(
            " ORDER BY {}",
            values
                .iter()
                .map(|s| format!(
                    "\"{}\" {}",
                    s.field,
                    if matches!(s.direction, ChatSortDirectionV2::Asc) {
                        "ASC"
                    } else {
                        "DESC"
                    }
                ))
                .collect::<Vec<_>>()
                .join(",")
        )
    }
}

/** Converts the given JSON value to an `SqlValue` object. */
fn json_to_sql_value(value: &Value) -> Result<SqlValue, AiDataError> {
    match value {
        Value::Null => Ok(SqlValue::Null),
        Value::Bool(v) => Ok(SqlValue::Integer(i64::from(*v))),
        Value::Number(v) => v
            .as_i64()
            .map(SqlValue::Integer)
            .or_else(|| v.as_f64().map(SqlValue::Real))
            .ok_or_else(|| AiDataError::invalid("invalid_filter", "Filter number is unsupported.")),
        Value::String(v) => Ok(SqlValue::Text(v.clone())),
        _ => Err(AiDataError::invalid(
            "invalid_filter",
            "Filter values must be scalar.",
        )),
    }
}

/** Selects rows from the database and returns them as JSON values.
 *
 * # Arguments
 * * `conn` - The database connection.
 * * `sql` - The SQL query to execute.
 * * `params` - The parameters for the SQL query.
 * * `fields` - The fields to include in the resulting JSON objects.
 *
 * # Returns
 * A vector of JSON values representing the selected rows.
 */
fn select_json_rows(
    conn: &Connection,
    sql: &str,
    params: &[SqlValue],
    fields: &[String],
    json_fields: &[&str],
) -> Result<Vec<Value>, AiDataError> {
    let mut statement = conn.prepare(sql).map_err(AiDataError::database)?;
    let mapped = statement
        .query_map(params_from_iter(params.iter()), |row| {
            let mut result = Map::new();
            for (index, field) in fields.iter().enumerate() {
                result.insert(
                    field.clone(),
                    sql_ref_to_json(row.get_ref(index)?, json_fields.contains(&field.as_str())),
                );
            }
            Ok(Value::Object(result))
        })
        .map_err(AiDataError::database)?;

    mapped
        .collect::<Result<Vec<_>, _>>()
        .map_err(AiDataError::database)
}

/** Converts an `SqlValueRef` to a JSON value, parsing curated JSON text fields when requested. */
fn sql_ref_to_json(value: ValueRef<'_>, parse_json: bool) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(v) => json!(v),
        ValueRef::Real(v) => json!(v),
        ValueRef::Text(v) => {
            let text = String::from_utf8_lossy(v).into_owned();
            if parse_json {
                serde_json::from_str(&text).unwrap_or(Value::String(text))
            } else {
                Value::String(text)
            }
        }
        ValueRef::Blob(_) => Value::Null,
    }
}

/** Returns the given metric's name based on the operation and field. */
fn metric_name(metric: &ChatMetricV2) -> String {
    if metric.field == "*" {
        "count".to_string()
    } else {
        format!(
            "{}_{}",
            match metric.operation {
                ChatMetricOperationV2::Count => "count",
                ChatMetricOperationV2::CountDistinct => "count_distinct",
                ChatMetricOperationV2::Min => "min",
                ChatMetricOperationV2::Max => "max",
                ChatMetricOperationV2::Sum => "sum",
                ChatMetricOperationV2::Average => "average",
                ChatMetricOperationV2::Median => "median",
                ChatMetricOperationV2::Stddev => "stddev",
            },
            metric.field
        )
    }
}

/**
 * Aggregates the given values based on the specified operation.
 *
 * # Returns
 * The aggregated value as a JSON value.
 */
fn aggregate_value(operation: &ChatMetricOperationV2, values: &[Value]) -> Value {
    match operation {
        ChatMetricOperationV2::Count => json!(values.iter().filter(|v| !v.is_null()).count()),
        ChatMetricOperationV2::CountDistinct => json!(values
            .iter()
            .filter(|v| !v.is_null())
            .map(|v| v.to_string())
            .collect::<HashSet<_>>()
            .len()),
        operation => {
            let nums = values.iter().filter_map(Value::as_f64).collect::<Vec<_>>();
            let Some(statistics) = numeric_statistics(&nums) else {
                return Value::Null;
            };
            let value = match operation {
                ChatMetricOperationV2::Min => Some(statistics.minimum),
                ChatMetricOperationV2::Max => Some(statistics.maximum),
                ChatMetricOperationV2::Sum => Some(statistics.sum),
                ChatMetricOperationV2::Average => Some(statistics.average),
                ChatMetricOperationV2::Median => Some(statistics.median),
                ChatMetricOperationV2::Stddev => statistics.sample_standard_deviation,
                _ => unreachable!(),
            };
            value.map(Value::from).unwrap_or(Value::Null)
        }
    }
}

/**
 * Returns the given time value bucketed according to the specified time bucket.
 *
 * # Example
 * Day: 2026-11-13 00:00:00 +02:00 -> 2026-11-13
 * Week: 2026-11-13 00:00:00 +02:00 -> 2026-11-09
 * Month: 2026-11-13 00:00:00 +02:00 -> 2026-11
 */
fn bucket_time(value: Option<&Value>, bucket: &ChatTimeBucketV2) -> Value {
    let Some(text) = value.and_then(Value::as_str) else {
        return Value::Null;
    };
    let date = if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        time.with_timezone(&Local).date_naive()
    } else if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        date
    } else {
        return Value::String(text.to_string());
    };

    Value::String(match bucket {
        ChatTimeBucketV2::Day => date.to_string(),
        ChatTimeBucketV2::Week => {
            (date - Days::new(date.weekday().num_days_from_monday() as u64)).to_string()
        }
        ChatTimeBucketV2::Month => date.format("%Y-%m").to_string(),
    })
}

/** Sorts the given JSON rows according to the specified sort criteria. */
fn sort_json_rows(rows: &mut [Value], sort: &[ChatSortV2]) {
    rows.sort_by(|a, b| {
        for spec in sort {
            let order = cmp_json(a.get(&spec.field), b.get(&spec.field));
            if order != Ordering::Equal {
                return if matches!(spec.direction, ChatSortDirectionV2::Asc) {
                    order
                } else {
                    order.reverse()
                };
            }
        }
        Ordering::Equal
    });
}

/**
 * Compares two JSON values, treating them as numbers if possible, otherwise as strings.
 *
 * # Returns
 * An `Ordering` indicating the relative order of the two values.
 */
fn cmp_json(a: Option<&Value>, b: Option<&Value>) -> Ordering {
    match (a.and_then(Value::as_f64), b.and_then(Value::as_f64)) {
        (Some(a), Some(b)) => a.total_cmp(&b),
        _ => (a.and_then(Value::as_str)).cmp(&b.and_then(Value::as_str)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::database_with_connection;

    #[test]
    fn calendar_dates_support_day_week_and_month_buckets() {
        let date = json!("2026-11-13");
        assert_eq!(
            bucket_time(Some(&date), &ChatTimeBucketV2::Day),
            json!("2026-11-13")
        );
        assert_eq!(
            bucket_time(Some(&date), &ChatTimeBucketV2::Week),
            json!("2026-11-09")
        );
        assert_eq!(
            bucket_time(Some(&date), &ChatTimeBucketV2::Month),
            json!("2026-11")
        );
    }

    #[test]
    fn every_filter_operator_builds_bounded_predicates_and_rejects_bad_shapes() {
        let def = definition(ChatDatasetV2::Games);
        let cases = [
            (ChatFilterOperatorV2::Eq, json!("ACC"), "=", 1),
            (ChatFilterOperatorV2::NotEq, json!("ACC"), "!=", 1),
            (ChatFilterOperatorV2::Gt, json!(1), ">", 1),
            (ChatFilterOperatorV2::Gte, json!(1), ">=", 1),
            (ChatFilterOperatorV2::Lt, json!(1), "<", 1),
            (ChatFilterOperatorV2::Lte, json!(1), "<=", 1),
        ];
        for (operator, value, sql_operator, parameter_count) in cases {
            let mut params = Vec::new();
            let clause = build_where(
                def,
                &[ChatFilterV2 {
                    field: "name".into(),
                    operator,
                    value,
                }],
                &None,
                &mut params,
            )
            .unwrap();
            assert_eq!(clause, format!(" WHERE \"name\" {sql_operator} ?"));
            assert_eq!(params.len(), parameter_count);
        }

        for (operator, value, expected_sql, expected_parameters) in [
            (
                ChatFilterOperatorV2::In,
                json!(["ACC", "LMU"]),
                " WHERE \"name\" IN (?,?)",
                2,
            ),
            (
                ChatFilterOperatorV2::NotIn,
                json!(["ACC", "LMU"]),
                " WHERE \"name\" NOT IN (?,?)",
                2,
            ),
            (
                ChatFilterOperatorV2::Between,
                json!([1, 2]),
                " WHERE \"name\" BETWEEN ? AND ?",
                2,
            ),
            (
                ChatFilterOperatorV2::Contains,
                json!("ACC"),
                " WHERE \"name\" LIKE ? ESCAPE '\\'",
                1,
            ),
            (
                ChatFilterOperatorV2::IsNull,
                Value::Null,
                " WHERE \"name\" IS NULL",
                0,
            ),
            (
                ChatFilterOperatorV2::IsNotNull,
                Value::Null,
                " WHERE \"name\" IS NOT NULL",
                0,
            ),
        ] {
            let mut params = Vec::new();
            let clause = build_where(
                def,
                &[ChatFilterV2 {
                    field: "name".into(),
                    operator,
                    value,
                }],
                &None,
                &mut params,
            )
            .unwrap();
            assert_eq!(clause, expected_sql);
            assert_eq!(params.len(), expected_parameters);
        }

        for (operator, value) in [
            (ChatFilterOperatorV2::In, json!("ACC")),
            (ChatFilterOperatorV2::NotIn, json!([])),
            (ChatFilterOperatorV2::Between, json!([1])),
            (ChatFilterOperatorV2::Contains, json!(1)),
        ] {
            let error = build_where(
                def,
                &[ChatFilterV2 {
                    field: "name".into(),
                    operator,
                    value,
                }],
                &None,
                &mut Vec::new(),
            )
            .unwrap_err();
            assert_eq!(error.code, "invalid_filter");
            assert!(!error.internal);
        }
    }

    #[test]
    fn relative_date_presets_resolve_to_half_open_ranges() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 13).unwrap();
        let range = |preset, amount| ChatDateRangeV2 {
            field: "ended_at".into(),
            preset,
            amount,
            start_date: None,
            end_date: None,
        };

        for (preset, amount, expected_start, expected_end) in [
            (ChatDatePresetV2::Today, None, "2026-11-13", "2026-11-14"),
            (
                ChatDatePresetV2::Yesterday,
                None,
                "2026-11-12",
                "2026-11-13",
            ),
            (ChatDatePresetV2::LastWeek, None, "2026-11-02", "2026-11-09"),
            (
                ChatDatePresetV2::LastMonth,
                None,
                "2026-10-01",
                "2026-11-01",
            ),
            (
                ChatDatePresetV2::LastNDays,
                Some(3),
                "2026-11-11",
                "2026-11-14",
            ),
            (
                ChatDatePresetV2::LastNWeeks,
                Some(2),
                "2026-10-31",
                "2026-11-14",
            ),
            (
                ChatDatePresetV2::LastNMonths,
                Some(2),
                "2026-09-13",
                "2026-11-14",
            ),
        ] {
            let resolved = resolve_local_date_range(&range(preset, amount), today).unwrap();
            assert_eq!(resolved.0.to_string(), expected_start);
            assert_eq!(resolved.1.to_string(), expected_end);
        }
    }

    #[test]
    fn query_validation_enforces_each_mode_specific_bound() {
        let def = definition(ChatDatasetV2::Games);
        let rows = ChatStructuredQueryV2::Rows {
            fields: vec!["game_id".into(); 13],
            filters: vec![],
            date_range: None,
            sort: vec![],
            limit: 20,
            offset: 0,
        };
        assert_eq!(
            validate_query(def, &rows).unwrap_err().code,
            "invalid_query_limits"
        );

        let mismatched_time_bucket = ChatStructuredQueryV2::Aggregate {
            metrics: vec![ChatMetricV2 {
                operation: ChatMetricOperationV2::Count,
                field: "*".into(),
            }],
            filters: vec![],
            date_range: None,
            group_by: vec![],
            time_field: Some("ended_at".into()),
            time_bucket: None,
            sort: vec![],
            limit: 20,
        };
        assert_eq!(
            validate_query(def, &mismatched_time_bucket)
                .unwrap_err()
                .code,
            "invalid_time_bucket"
        );

        let non_numeric_metric = ChatStructuredQueryV2::Aggregate {
            metrics: vec![ChatMetricV2 {
                operation: ChatMetricOperationV2::Average,
                field: "name".into(),
            }],
            time_field: None,
            time_bucket: None,
            filters: vec![],
            date_range: None,
            group_by: vec![],
            sort: vec![],
            limit: 20,
        };
        assert_eq!(
            validate_query(def, &non_numeric_metric).unwrap_err().code,
            "invalid_metric"
        );

        let duplicate_comparison = ChatStructuredQueryV2::Compare {
            ids: vec!["same".into(), "same".into()],
            fields: vec!["name".into()],
        };
        assert_eq!(
            validate_query(def, &duplicate_comparison).unwrap_err().code,
            "invalid_comparison"
        );
    }

    #[test]
    fn current_week_and_month_cover_the_complete_calendar_period() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 13).unwrap();
        let this_week = ChatDateRangeV2 {
            field: "scheduled_start_date".into(),
            preset: ChatDatePresetV2::ThisWeek,
            amount: None,
            start_date: None,
            end_date: None,
        };
        assert_eq!(
            resolve_local_date_range(&this_week, today).unwrap(),
            (
                NaiveDate::from_ymd_opt(2026, 11, 9).unwrap(),
                NaiveDate::from_ymd_opt(2026, 11, 16).unwrap()
            )
        );

        let this_month = ChatDateRangeV2 {
            preset: ChatDatePresetV2::ThisMonth,
            ..this_week
        };
        assert_eq!(
            resolve_local_date_range(&this_month, today).unwrap(),
            (
                NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
            )
        );
    }

    #[test]
    fn date_only_ranges_keep_calendar_boundaries_while_timestamps_use_utc() {
        let explicit = ChatDateRangeV2 {
            field: "scheduled_start_date".into(),
            preset: ChatDatePresetV2::Explicit,
            amount: None,
            start_date: Some("2026-11-13".into()),
            end_date: Some("2026-11-14".into()),
        };
        assert_eq!(
            resolve_date_range(&explicit, true).unwrap(),
            ("2026-11-13".into(), "2026-11-15".into())
        );

        let (start, end) = resolve_date_range(&explicit, false).unwrap();
        assert_eq!(
            DateTime::parse_from_rfc3339(&start)
                .unwrap()
                .with_timezone(&Local)
                .date_naive(),
            NaiveDate::from_ymd_opt(2026, 11, 13).unwrap()
        );
        assert_eq!(
            DateTime::parse_from_rfc3339(&end)
                .unwrap()
                .with_timezone(&Local)
                .date_naive(),
            NaiveDate::from_ymd_opt(2026, 11, 15).unwrap()
        );
    }

    #[test]
    fn row_ordering_appends_stable_identity_tie_breakers() {
        assert_eq!(
            effective_sort(&[], definition(ChatDatasetV2::Laps)),
            vec![
                ChatSortV2 {
                    field: "session_ended_at".into(),
                    direction: ChatSortDirectionV2::Desc,
                },
                ChatSortV2 {
                    field: "lap_id".into(),
                    direction: ChatSortDirectionV2::Asc,
                },
            ]
        );
        assert_eq!(
            build_order_from_effective(&effective_sort(&[], definition(ChatDatasetV2::Laps))),
            " ORDER BY \"session_ended_at\" DESC,\"lap_id\" ASC"
        );
        assert_eq!(
            build_order_from_effective(&effective_sort(
                &[ChatSortV2 {
                    field: "lap_time_ms".into(),
                    direction: ChatSortDirectionV2::Asc,
                }],
                definition(ChatDatasetV2::Laps)
            )),
            " ORDER BY \"lap_time_ms\" ASC,\"lap_id\" ASC"
        );
    }

    #[test]
    fn every_non_star_metric_field_is_backend_allowlisted() {
        for operation in [
            ChatMetricOperationV2::Count,
            ChatMetricOperationV2::CountDistinct,
        ] {
            let query = ChatStructuredQueryV2::Aggregate {
                metrics: vec![ChatMetricV2 {
                    operation,
                    field: "source_path\" FROM setups --".into(),
                }],
                filters: vec![],
                date_range: None,
                group_by: vec![],
                time_field: None,
                time_bucket: None,
                sort: vec![],
                limit: 20,
            };
            assert_eq!(
                validate_query(definition(ChatDatasetV2::Setups), &query)
                    .unwrap_err()
                    .code,
                "invalid_field"
            );
        }
    }

    #[test]
    fn feedback_severity_is_not_exposed_as_a_numeric_metric() {
        assert!(!FEEDBACK_NUMERIC.contains(&"severity"));
    }

    #[test]
    fn row_and_aggregate_queries_are_bounded_and_calculated_in_backend() {
        let mut conn = database_with_connection();
        conn.execute_batch("CREATE TABLE tracks(id TEXT PRIMARY KEY,name TEXT,abbreviation TEXT,is_clockwise INTEGER);CREATE TABLE track_layouts(id TEXT PRIMARY KEY,track_id TEXT,name TEXT,length INTEGER,turns INTEGER);INSERT INTO tracks VALUES('track','Spa','SPA',1);INSERT INTO track_layouts VALUES('layout','track','GP',7004,20);INSERT INTO sessions(id,game_id,layout_id,car_id,status,length,session_type,is_online,started_at,ended_at,conditions,average_temperature,analysis_status,analysis_metrics,analysis_feedback,is_synced,sync_excluded,needs_setup_link_refresh) VALUES('s','game-1','layout','car-1','finished',1000,'practice',0,'2026-01-01T10:00:00Z','2026-01-01T11:00:00Z','dry',20,'completed','[]','[]',0,0,0);INSERT INTO laps VALUES('l1','s',1,90000,30000,30000,30000,1,NULL,'dry','clear',20,30,'optimal',1,0,'north'),('l2','s',2,92000,30000,31000,31000,1,NULL,'dry','clear',20,30,'optimal',1,0,'north');").unwrap();
        let result = execute_structured_query(
            &mut conn,
            ChatDatasetV2::Laps,
            &ChatStructuredQueryV2::Aggregate {
                metrics: vec![
                    ChatMetricV2 {
                        operation: ChatMetricOperationV2::Median,
                        field: "lap_time_ms".into(),
                    },
                    ChatMetricV2 {
                        operation: ChatMetricOperationV2::Stddev,
                        field: "lap_time_ms".into(),
                    },
                ],
                filters: vec![],
                date_range: None,
                group_by: vec![],
                time_field: None,
                time_bucket: None,
                sort: vec![],
                limit: 20,
            },
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(result["groups"][0]["median_lap_time_ms"], 91000.0);
        assert_eq!(result["groups"][0]["stddev_lap_time_ms"], 1414.214);
        assert_eq!(
            result["groups"][0]["variation_lap_time_ms_percentage"],
            1.554
        );
        assert_eq!(result["groups"][0]["consistency_lap_time_ms_score"], 87.567);

        let rows = execute_structured_query(
            &mut conn,
            ChatDatasetV2::Laps,
            &ChatStructuredQueryV2::Rows {
                fields: vec!["lap_id".into(), "lap_time_ms".into()],
                filters: vec![ChatFilterV2 {
                    field: "is_valid".into(),
                    operator: ChatFilterOperatorV2::Eq,
                    value: json!(1),
                }],
                date_range: None,
                sort: vec![ChatSortV2 {
                    field: "lap_time_ms".into(),
                    direction: ChatSortDirectionV2::Desc,
                }],
                limit: 1,
                offset: 0,
            },
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(rows["meta"]["total_matches"], 2);
        assert_eq!(rows["meta"]["next_offset"], 1);
        assert_eq!(rows["meta"]["limit"], 1);
        assert_eq!(rows["meta"]["offset"], 0);
        assert_eq!(
            rows["meta"]["sort"],
            json!([
                {"field":"lap_time_ms","direction":"desc"},
                {"field":"lap_id","direction":"asc"}
            ])
        );
        assert_eq!(rows["rows"][0]["lap_id"], "l2");

        let comparison = execute_structured_query(
            &mut conn,
            ChatDatasetV2::Laps,
            &ChatStructuredQueryV2::Compare {
                ids: vec!["l1".into(), "l2".into()],
                fields: vec!["lap_time_ms".into()],
            },
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(
            comparison["delta_second_minus_first"]["lap_time_ms"],
            2000.0
        );
    }

    #[test]
    fn empty_stddev_groups_keep_all_derived_fields_as_null() {
        let mut conn = database_with_connection();
        conn.execute_batch(
            "CREATE TABLE tracks(id TEXT PRIMARY KEY,name TEXT,abbreviation TEXT,is_clockwise INTEGER);
             CREATE TABLE track_layouts(id TEXT PRIMARY KEY,track_id TEXT,name TEXT,length INTEGER,turns INTEGER);",
        )
        .unwrap();
        let result = execute_structured_query(
            &mut conn,
            ChatDatasetV2::DailyChallenges,
            &ChatStructuredQueryV2::Aggregate {
                metrics: vec![ChatMetricV2 {
                    operation: ChatMetricOperationV2::Stddev,
                    field: "target_value".into(),
                }],
                filters: vec![],
                date_range: None,
                group_by: vec![],
                time_field: None,
                time_bucket: None,
                sort: vec![],
                limit: 20,
            },
            &CancellationToken::new(),
        )
        .unwrap();

        assert!(result["groups"][0]["stddev_target_value"].is_null());
        assert!(result["groups"][0]["variation_target_value_percentage"].is_null());
        assert!(result["groups"][0]["consistency_target_value_score"].is_null());
    }

    #[test]
    fn curated_nested_json_fields_are_returned_as_json_values() {
        let mut conn = database_with_connection();
        conn.execute_batch(
            r#"CREATE TABLE tracks(id TEXT PRIMARY KEY,name TEXT,abbreviation TEXT,is_clockwise INTEGER);
               CREATE TABLE track_layouts(id TEXT PRIMARY KEY,track_id TEXT,name TEXT,length INTEGER,turns INTEGER);
               INSERT INTO tracks VALUES('track','Spa','SPA',1);
               INSERT INTO track_layouts VALUES('layout','track','GP',7004,20);
               INSERT INTO sessions(id,game_id,layout_id,car_id,status,length,session_type,is_online,started_at,ended_at,conditions,average_temperature,analysis_status,analysis_metrics,analysis_feedback,is_synced,sync_excluded,needs_setup_link_refresh)
               VALUES('s','game-1','layout','car-1','finished',1000,'practice',0,'2026-01-01T10:00:00Z','2026-01-01T11:00:00Z','dry',20,'completed','[]','[]',0,0,0);
               INSERT INTO session_ai_analyses(session_id,status,generation_id,output_json,model_id,model_revision,prompt_version,requested_at)
               VALUES('s','completed','generation','{"session_summary":"Good session","main_strengths":["Stable exits"],"main_weaknesses":["Brake release"],"prioritized_actions":[{"priority":1,"action":"Practice releases","explanation":"Improve balance"}]}','model','revision','analysis.v1','2026-01-01T11:01:00Z');"#,
        )
        .unwrap();

        let result = execute_structured_query(
            &mut conn,
            ChatDatasetV2::Sessions,
            &ChatStructuredQueryV2::Rows {
                fields: vec![
                    "session_id".into(),
                    "ai_main_strengths".into(),
                    "ai_main_weaknesses".into(),
                    "ai_prioritized_actions".into(),
                ],
                filters: vec![],
                date_range: None,
                sort: vec![],
                limit: 20,
                offset: 0,
            },
            &CancellationToken::new(),
        )
        .unwrap();

        assert_eq!(result["rows"][0]["ai_main_strengths"][0], "Stable exits");
        assert_eq!(result["rows"][0]["ai_main_weaknesses"][0], "Brake release");
        assert_eq!(
            result["rows"][0]["ai_prioritized_actions"][0]["priority"],
            1
        );
    }

    #[test]
    fn multirow_datasets_compare_two_parent_records_by_stable_keys() {
        let mut conn = database_with_connection();
        conn.execute_batch(
            "CREATE TABLE tracks(id TEXT PRIMARY KEY,name TEXT,abbreviation TEXT,is_clockwise INTEGER);
             CREATE TABLE track_layouts(id TEXT PRIMARY KEY,track_id TEXT,name TEXT,length INTEGER,turns INTEGER);
             INSERT INTO tracks VALUES('track','Spa','SPA',1);
             INSERT INTO track_layouts VALUES('layout','track','GP',7004,20);",
        )
        .unwrap();
        let insert_session = "INSERT INTO sessions(id,game_id,layout_id,car_id,status,length,session_type,is_online,started_at,ended_at,conditions,average_temperature,analysis_status,analysis_metrics,analysis_feedback,is_synced,sync_excluded,needs_setup_link_refresh) VALUES(?1,'game-1','layout','car-1','finished',1000,'practice',0,'2026-01-01T10:00:00Z',?2,'dry',20,'completed',?3,?4,0,0,0)";
        conn.execute(
            insert_session,
            rusqlite::params![
                "s1",
                "2026-01-01T11:00:00Z",
                r#"[{"metrics_type":"pace consistency","value":80,"confidence":0.9,"sample_count":5}]"#,
                r#"[{"feedback_type":"weakness","message":"Brake earlier","corner":1,"confidence":0.6,"supporting_lap_ids":["lap-1"]},{"feedback_type":"weakness","message":"Release more consistently","corner":1,"confidence":0.8,"supporting_lap_ids":["lap-2"]}]"#
            ],
        )
        .unwrap();
        conn.execute(
            insert_session,
            rusqlite::params![
                "s2",
                "2026-01-02T11:00:00Z",
                r#"[{"metrics_type":"pace consistency","value":86,"confidence":0.95,"sample_count":6}]"#,
                r#"[{"feedback_type":"weakness","message":"Brake consistently","corner":1,"confidence":0.8,"supporting_lap_ids":["lap-3"]},{"feedback_type":"weakness","message":"Release smoothly","corner":1,"confidence":1.0,"supporting_lap_ids":["lap-4"]}]"#
            ],
        )
        .unwrap();

        let metrics = execute_structured_query(
            &mut conn,
            ChatDatasetV2::AnalysisMetrics,
            &ChatStructuredQueryV2::Compare {
                ids: vec!["s1".into(), "s2".into()],
                fields: vec!["metric_type".into(), "score".into()],
            },
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(metrics["records"][0]["items"].as_array().unwrap().len(), 1);
        assert_eq!(
            metrics["delta_second_minus_first"][0]["values"]["score"],
            6.0
        );

        let feedback = execute_structured_query(
            &mut conn,
            ChatDatasetV2::AnalysisFeedback,
            &ChatStructuredQueryV2::Compare {
                ids: vec!["s1".into(), "s2".into()],
                fields: vec![
                    "feedback_type".into(),
                    "corner".into(),
                    "confidence".into(),
                    "supporting_lap_ids".into(),
                ],
            },
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(
            (feedback["delta_second_minus_first"][0]["values"]["confidence"]
                .as_f64()
                .unwrap()
                - 0.2)
                .abs()
                < 1e-9
        );
        assert_eq!(
            feedback["delta_second_minus_first"][0]["aggregation"],
            "average"
        );
        assert_eq!(
            feedback["delta_second_minus_first"][0]["first_item_count"],
            2
        );
        assert!(feedback["records"][0]["items"][0]["supporting_lap_ids"].is_array());

        conn.execute_batch(
            "INSERT INTO setups(id,name,game_id,track_id,car_id,conditions,source_path,values_hash,created_at,last_updated_at,is_synced,sync_excluded,server_is_public) VALUES
                ('setup-a','A','game-1','track','car-1','dry','a','ha','2026-01-01','2026-01-01',0,0,0),
                ('setup-b','B','game-1','track','car-1','dry','b','hb','2026-01-01','2026-01-01',0,0,0);
             INSERT INTO setup_values VALUES
                ('setup-a','tyres','pressure',26.0,NULL,'psi'),
                ('setup-b','tyres','pressure',27.5,NULL,'psi');",
        )
        .unwrap();
        let setup_values = execute_structured_query(
            &mut conn,
            ChatDatasetV2::SetupValues,
            &ChatStructuredQueryV2::Compare {
                ids: vec!["setup-a".into(), "setup-b".into()],
                fields: vec!["category".into(), "key".into(), "value".into()],
            },
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(
            setup_values["delta_second_minus_first"][0]["values"]["value"],
            1.5
        );
    }

    #[test]
    fn unknown_and_excluded_fields_are_rejected() {
        let query = ChatStructuredQueryV2::Rows {
            fields: vec!["source_path".into()],
            filters: vec![],
            date_range: None,
            sort: vec![],
            limit: 20,
            offset: 0,
        };
        assert_eq!(
            validate_query(definition(ChatDatasetV2::Setups), &query)
                .unwrap_err()
                .code,
            "invalid_field"
        );
    }

    #[test]
    fn every_curated_dataset_prepares_without_exposing_internal_columns() {
        let mut conn = database_with_connection();
        conn.execute_batch(
            "CREATE TABLE tracks(id TEXT PRIMARY KEY,name TEXT,abbreviation TEXT,is_clockwise INTEGER);
             CREATE TABLE track_layouts(id TEXT PRIMARY KEY,track_id TEXT,name TEXT,length INTEGER,turns INTEGER);
             CREATE TABLE users(id TEXT PRIMARY KEY,name TEXT,created_at TEXT,last_updated_at TEXT,
                launch_on_system_startup INTEGER,launch_in_background_on_system_startup INTEGER,
                minimize_to_system_tray INTEGER,enable_sound_effects INTEGER,unit TEXT,language TEXT,
                theme TEXT,accent_color TEXT,font_size INTEGER,show_animations INTEGER,
                show_confidence_on_analysis INTEGER,auto_detect_games INTEGER,default_udp_port INTEGER,
                default_sampling_rate TEXT,session_auto_start INTEGER,feedback_detail_level TEXT,
                coaching_style TEXT,training_plan_intensity TEXT,enable_hardware_acceleration INTEGER,
                auto_sync_sessions INTEGER,session_sync_mode TEXT,synced_session_visibility TEXT,
                auto_sync_setups INTEGER,synced_setup_visibility TEXT);",
        )
        .unwrap();
        let cases = [
            (ChatDatasetV2::Sessions, "session_id"),
            (ChatDatasetV2::Laps, "lap_id"),
            (ChatDatasetV2::AnalysisMetrics, "session_id"),
            (ChatDatasetV2::AnalysisFeedback, "session_id"),
            (ChatDatasetV2::Setups, "setup_id"),
            (ChatDatasetV2::SetupValues, "setup_id"),
            (ChatDatasetV2::TrainingPlans, "plan_id"),
            (ChatDatasetV2::TrainingWeeks, "week_id"),
            (ChatDatasetV2::Workouts, "workout_id"),
            (ChatDatasetV2::DailyChallenges, "challenge_id"),
            (ChatDatasetV2::Preferences, "name"),
            (ChatDatasetV2::Games, "game_id"),
            (ChatDatasetV2::TrackLayouts, "layout_id"),
            (ChatDatasetV2::Cars, "car_id"),
        ];
        for (dataset, field) in cases {
            let result = execute_structured_query(
                &mut conn,
                dataset,
                &ChatStructuredQueryV2::Rows {
                    fields: vec![field.into()],
                    filters: vec![],
                    date_range: None,
                    sort: vec![],
                    limit: 1,
                    offset: 0,
                },
                &CancellationToken::new(),
            );
            assert!(result.is_ok(), "{dataset:?}: {result:?}");
        }
        assert!(!SESSION_FIELDS.contains(&"sync_owner_id"));
        assert!(!SETUP_FIELDS.contains(&"source_path"));
        assert!(!SETUP_FIELDS.contains(&"values_hash"));
    }

    #[test]
    fn filter_values_are_bound_as_inert_data() {
        let mut conn = database_with_connection();
        conn.execute(
            "UPDATE games SET name=?1 WHERE id='game-1'",
            ["x' OR 1=1 --"],
        )
        .unwrap();
        let result = execute_structured_query(
            &mut conn,
            ChatDatasetV2::Games,
            &ChatStructuredQueryV2::Rows {
                fields: vec!["game_id".into(), "name".into()],
                filters: vec![ChatFilterV2 {
                    field: "name".into(),
                    operator: ChatFilterOperatorV2::Eq,
                    value: json!("x' OR 1=1 --"),
                }],
                date_range: None,
                sort: vec![],
                limit: 20,
                offset: 0,
            },
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(result["rows"].as_array().unwrap().len(), 1);
        assert_eq!(result["rows"][0]["name"], "x' OR 1=1 --");
    }
}
