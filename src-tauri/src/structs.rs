use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use crate::telemetry::model;
use model::TelemetryRuntime;

pub struct AppState {
    pub db_connection: Arc<Mutex<Connection>>,
    pub telemetry: TelemetryRuntime,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct AnalysisMetrics {
    pub metrics_type: String,
    pub value: i32,
    pub raw_value: Option<f64>,
    pub unit: Option<String>,
    pub confidence: f32,
    pub sample_count: i32,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct AnalysisFeedback {
    pub feedback_type: String,
    pub message: String,
    pub corner: Option<i32>,
    pub severity: Option<String>,
    pub confidence: f32,
    pub estimated_time_loss: Option<i32>, // milliseconds
    pub evidence: Option<String>,
    pub supporting_lap_ids: Vec<String>,
    pub track_position_start: Option<f32>,
    pub track_position_end: Option<f32>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Session {
    pub id: String,
    pub user_id: Option<String>,
    pub game_id: String,
    pub layout_id: String,
    pub car_id: String,
    pub status: String,
    pub length: i64,
    pub session_type: String,
    pub is_online: bool,
    pub started_at: String,
    pub ended_at: String,
    pub conditions: String,
    pub average_temperature: f32,
    pub analysis_status: String,
    pub analysis_generated_at: Option<String>,
    pub reference_lap_id: Option<String>,
    pub analysis_metrics: Vec<AnalysisMetrics>,
    pub analysis_feedback: Vec<AnalysisFeedback>,
    pub is_synced: bool,
    pub sync_excluded: bool,
    pub sync_owner_id: Option<String>,
    pub server_is_public: Option<bool>,
    pub last_synced_metadata_hash: Option<String>,
    pub needs_setup_link_refresh: bool,
    pub laps: Vec<Lap>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct SessionSyncMetadataUpdate {
    pub id: String,
    pub is_synced: bool,
    pub sync_excluded: bool,
    pub sync_owner_id: Option<String>,
    pub server_is_public: Option<bool>,
    pub last_synced_metadata_hash: Option<String>,
    pub needs_setup_link_refresh: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Lap {
    pub id: String,
    pub session_id: String,
    pub lap_number: i32,
    pub lap_time: i32,
    pub sector1_time: i32,
    pub sector2_time: i32,
    pub sector3_time: i32,
    pub is_valid: bool,
    pub setup_id: Option<String>,
    pub track_conditions: String,
    pub weather: String,
    pub air_temperature: f32,
    pub track_temperature: f32,
    pub grip_level: String,
    pub rubber_level: f32,
    pub wind_speed: f32,
    pub wind_direction: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct SetupValue {
    pub setup_id: String,
    pub category: String,
    pub key: String,
    pub value: f32,
    pub additional_value: Option<String>,
    pub unit: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct SetupValueWithoutId {
    pub category: String,
    pub key: String,
    pub value: f32,
    pub additional_value: Option<String>,
    pub unit: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Setup {
    pub id: String,
    pub name: String,
    pub user_id: Option<String>,
    pub game_id: String,
    pub track_id: String,
    pub car_id: Option<String>,
    pub conditions: String,
    pub created_at: String,
    pub last_updated_at: String,
    pub is_synced: bool,
    pub sync_excluded: bool,
    pub sync_owner_id: Option<String>,
    pub server_is_public: Option<bool>,
    pub source_path: String,
    pub values_hash: String,
    pub values: Vec<SetupValueWithoutId>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct SetupSyncMetadataUpdate {
    pub id: String,
    pub is_synced: bool,
    pub sync_excluded: bool,
    pub sync_owner_id: Option<String>,
    pub server_is_public: Option<bool>,
    pub refresh_dependent_session_links: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct TrainingPlan {
    pub id: String,
    pub user_id: Option<String>,
    pub game_id: String,
    pub car_class: String,
    pub focus_metric_id: String,
    pub focus_metric_baseline_score: Option<i32>,
    pub focus_metric_final_score: Option<i32>,
    pub is_result_seen: bool,
    pub name: String,
    pub description: Option<String>,
    pub status: String,
    pub created_at: String,
    pub last_updated_at: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct TrainingWeek {
    pub id: String,
    pub training_id: String,
    pub week_number: i32,
    pub name: String,
    pub description: Option<String>,
    pub status: String,
    pub scheduled_start_date: String,
    pub scheduled_end_date: String,
    pub last_updated_at: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Workout {
    pub id: String,
    pub training_week_id: String,
    pub order_number: i32,
    pub name: String,
    pub description: Option<String>,
    pub duration: i32,
    pub layout_id: Option<String>,
    pub status: String,
    pub last_updated_at: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct DailyChallenge {
    pub id: String,
    pub name: String,
    pub description: String,
    pub challenge_type: String,
    pub layout_id: Option<String>,
    pub target_value: i32,
    pub current_value: i32,
    pub last_updated_at: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct AnalysisFeedbackGroup {
    pub strengths: Vec<AnalysisFeedback>,
    pub weaknesses: Vec<AnalysisFeedback>,
    pub tips: Vec<AnalysisFeedback>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub abbreviation: String,
    pub location: Option<String>,
    pub is_auto_detected: bool,
    pub version: Option<String>,
}

pub struct SeedGame {
    pub id: &'static str,
    pub name: &'static str,
    pub abbreviation: &'static str,
}

#[derive(Serialize, Clone, Debug)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub abbreviation: String,
    pub is_clockwise: bool,
}

pub struct SeedTrack {
    pub id: &'static str,
    pub name: &'static str,
    pub abbreviation: &'static str,
    pub is_clockwise: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct TrackLayout {
    pub id: String,
    pub track_id: String,
    pub name: String,
    pub length: i32,
    pub turns: i32,
}

pub struct SeedTrackLayout {
    pub id: &'static str,
    pub track_id: &'static str,
    pub name: &'static str,
    pub length: i32,
    pub turns: i32,
}

#[derive(Serialize, Clone, Debug)]
pub struct Car {
    pub id: String,
    pub name: String,
    pub class: String,
}

pub struct SeedCar {
    pub id: &'static str,
    pub name: &'static str,
    pub class: &'static str,
}

/* analysis */
#[derive(Serialize, Clone)]
pub struct AnalysisLapInput {
    pub id: String,
    pub lap_number: i32,
    pub lap_time: i32,
    pub is_valid: bool,
    pub track_conditions: String,
    pub weather: String,
    pub air_temperature: f32,
    pub track_temperature: f32,
    pub grip_level: String,
    pub telemetry_path: String,
}

#[derive(Serialize)]
pub struct AnalysisInput {
    pub session_id: String,
    pub game_id: String,
    pub layout_id: String,
    pub car_id: String,
    pub layout_length: i32,
    pub conditions: String,
    pub ended_at: String,
    pub corner_map_path: Option<String>,
    pub model_directory: String,
    pub laps: Vec<AnalysisLapInput>,
}

#[derive(Deserialize)]
pub struct AnalysisOutput {
    pub reference_lap_id: Option<String>,
    pub metrics: Vec<AnalysisMetrics>,
    pub feedback: Vec<AnalysisFeedback>,
}

#[derive(Serialize)]
pub struct AnalysisTrainingSessionInput {
    pub session_id: String,
    pub ended_at: String,
    pub conditions: String,
    pub laps: Vec<AnalysisLapInput>,
}

#[derive(Serialize)]
pub struct AnalysisTrainingInput {
    pub game_id: String,
    pub layout_id: String,
    pub car_id: String,
    pub layout_length: i32,
    pub corner_map_path: Option<String>,
    pub model_directory: String,
    pub sessions: Vec<AnalysisTrainingSessionInput>,
}

#[derive(Deserialize)]
pub struct AnalysisTrainingOutput {
    pub trained: bool,
    pub reason: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct AnalysisStatusEvent {
    pub session_id: String,
    pub status: String,
}

#[derive(Serialize, Clone)]
pub struct SessionFinalizedEvent {
    pub session_id: String,
}

/* analysis overall feedback */
#[derive(Debug)]
pub struct RecentSessionMetrics {
    pub metrics: Vec<AnalysisMetrics>,
}

#[derive(Debug)]
pub struct AggregatedMetric {
    pub name: String,
    pub score: i32,
    pub confidence: f32,
    pub session_count: usize,
}

#[derive(Default)]
pub struct MetricAccumulator {
    pub weighted_score_sum: f64,
    pub score_weight_sum: f64,
    pub confidence_sum: f64,
    pub recency_weight_sum: f64,
    pub session_count: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct OverallScores {
    pub current_skill_score: Option<i32>,
    pub previous_skill_score: Option<i32>,
    pub current_consistency_score: Option<i32>,
    pub previous_consistency_score: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CornerDefinition {
    pub number: u32,
    pub name: String,
    pub start: f64,
    pub end: f64,
}

pub type CornerMapRecord = BTreeMap<String, Vec<CornerDefinition>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutCategory {
    Short,
    Medium,
    Long,
    Large,
    HeavyBraking,
    TrailBraking,
    Technical,
    SlowCorners,
    MediumSpeedCorners,
    HighSpeedCorners,
    Chicanes,
    TractionFocused,
    KerbHeavy,
    Bumpy,
    ElevationChanges,
    LongStraights,
    TyreManagement,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TrainingPlanOption {
    pub id: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoachingStyle {
    Motivational,
    Balanced,
    Analytical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrainingIntensity {
    Light,
    Medium,
    Intense,
    Dev,
}

#[derive(Serialize, Clone, Debug)]
pub struct GeneratedTrainingPlan {
    pub training_plan: TrainingPlan,
    pub weeks: Vec<TrainingWeek>,
    pub workouts: Vec<Workout>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PendingWorkout {
    pub training_plan_id: String,
    pub training_week_id: String,
    pub workout_id: String,
    pub duration: i32,
    pub layout_id: Option<String>,
    pub car_class: String,
    pub focus_metric_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrainingPlanAiStatus {
    Pending,
    Completed,
    Failed,
    NotAvailable,
    Cancelled,
}

impl TrainingPlanAiStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::NotAvailable => "not_available",
            Self::Cancelled => "cancelled",
        }
    }
}

impl TryFrom<&str> for TrainingPlanAiStatus {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "pending" => Ok(Self::Pending),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "not_available" => Ok(Self::NotAvailable),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(format!("Unknown training plan AI status '{value}'")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TrainingPlanAiWorkoutEnhancement {
    pub workout_id: String,
    pub instructions: String,
    pub success_criteria: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TrainingPlanAiWeekEnhancement {
    pub week_id: String,
    pub description: String,
    pub objective: String,
    pub workouts: Vec<TrainingPlanAiWorkoutEnhancement>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TrainingPlanAiOutput {
    pub plan_name: String,
    pub plan_description: String,
    pub weeks: Vec<TrainingPlanAiWeekEnhancement>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiErrorDetails {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

/** Represents how and when an AI result was generated. */
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiProvenance {
    pub model_id: String,
    pub model_revision: String,
    pub model_sha256: Option<String>,
    pub quantization: Option<String>,
    pub prompt_version: String,
    pub reasoning_mode: Option<String>,
    pub sampling_seed: Option<u32>,
    pub requested_at: String,
    pub completed_at: Option<String>,
    pub latency_ms: Option<u64>,
    pub load_duration_ms: Option<u64>,
    pub generation_duration_ms: Option<u64>,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrainingPlanAiEnhancement {
    pub training_plan_id: String,
    pub status: TrainingPlanAiStatus,
    pub generation_id: String,
    pub runtime_request_id: Option<String>,
    pub output: Option<TrainingPlanAiOutput>,
    pub error: Option<AiErrorDetails>,
    pub provenance: AiProvenance,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrainingPlanAiStatusEvent {
    pub training_plan_id: String,
    pub status: TrainingPlanAiStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionAiAnalysisStatus {
    Pending,
    Completed,
    Failed,
    NotAvailable,
}

impl SessionAiAnalysisStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::NotAvailable => "not_available",
        }
    }
}

impl TryFrom<&str> for SessionAiAnalysisStatus {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "pending" => Ok(Self::Pending),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "not_available" => Ok(Self::NotAvailable),
            _ => Err(format!("Unknown session AI analysis status '{value}'")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SessionAiCoachingAction {
    pub priority: i32,
    pub action: String,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SessionAiAnalysisOutput {
    pub session_summary: String,
    pub main_strengths: Vec<String>,
    pub main_weaknesses: Vec<String>,
    pub prioritized_actions: Vec<SessionAiCoachingAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionAiAnalysis {
    pub session_id: String,
    pub status: SessionAiAnalysisStatus,
    pub generation_id: String,
    pub runtime_request_id: Option<String>,
    pub output: Option<SessionAiAnalysisOutput>,
    pub error: Option<AiErrorDetails>,
    pub provenance: AiProvenance,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionAiAnalysisStatusEvent {
    pub session_id: String,
    pub status: SessionAiAnalysisStatus,
}
