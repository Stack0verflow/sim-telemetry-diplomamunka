use acc_shared_memory_rs::datatypes::{Vector3f, Wheels};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap, path::PathBuf, sync::{Arc, Mutex},
};
use tauri::async_runtime::JoinHandle;

pub struct AppState {
    pub listener: Mutex<Option<JoinHandle<()>>>,
    pub session: Arc<Mutex<Option<Session>>>,
    pub db_connection: Arc<Mutex<Connection>>,
    pub active_telemetry_file: Arc<Mutex<Option<PathBuf>>>,
    pub session_type: Arc<Mutex<String>>,
    pub is_session_online: Arc<Mutex<bool>>,
    pub session_game_name: Arc<Mutex<String>>,
    pub session_track_abbreviation: Arc<Mutex<String>>,
    pub session_car_name: Arc<Mutex<String>>,
}

pub struct ActiveTelemetryLap {
    pub lap_id: String,
    pub lap_type: String,
    pub path: PathBuf,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct TelemetryData {
    pub physics: PhysicsData,
    pub session: SessionData,
    pub static_info: StaticData,
    pub timestamp: u64,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct PhysicsData {
    pub throttle: f32,
    pub brake: f32,
    pub fuel: f32,
    pub gear: i32,
    pub rpm: i32,
    pub steering_angle: f32,
    pub speed: f32,
    pub tyre_temps: Wheels,
    pub tc_level: i32,
    pub tc_cut_level: i32,
    pub engine_map: i32,
    pub abs_level: i32,
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    pub is_pit_limiter_on: bool,
    pub air_temp: f32,
    pub road_temp: f32,
    pub brake_bias: f32,
    pub is_ignition_on: bool,
    pub is_starter_engine_on: bool,
    pub is_engine_running: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct SessionData {
    pub game_status: String,
    pub session_type: String,
    pub current_lap_time: i32,
    pub is_valid_lap: bool,
    pub delta_lap_time: i32,
    pub last_lap_time: i32,
    pub best_lap_time: i32,
    pub completed_laps: i32,
    pub session_time_left: f32,
    pub is_pitting: bool,
    pub is_in_pit_lane: bool,
    pub current_sector: i32,
    pub last_sector_time: i32,
    pub tyre_compound: String,
    pub normalized_track_position: f32,
    pub active_cars: i32,
    pub position: i32,
    pub car_coordinates: Option<Vector3f>,
    pub flag_type: String,
    pub wind_speed: f32,
    pub wind_direction: f32,
    pub fuel_estimated_laps: f32,
    pub track_grip: String,
    pub rain_intensity: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct StaticData {
    pub game_name: String,
    pub car_model: String,
    pub track_name: String,
    pub max_rpm: i32,
    pub max_fuel: f32,
    pub is_online: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CleanedTelemetryData {
    pub physics: CleanedPhysicsData,
    pub session: CleanedSessionData,
    pub static_info: CleanedStaticData,
    pub timestamp: u64,
    pub session_id: String,
    pub lap_id: String,
    pub lap_type: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CleanedPhysicsData {
    pub throttle: f32,
    pub brake: f32,
    pub fuel: f32,
    pub gear: i32,
    pub rpm: i32,
    pub steering_angle: f32,
    pub speed: f32,
    pub tyre_temps: Wheels,
    pub tc_level: i32,
    pub tc_cut_level: i32,
    pub engine_map: i32,
    pub abs_level: i32,
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    pub is_pit_limiter_on: bool,
    pub air_temp: f32,
    pub road_temp: f32,
    pub brake_bias: f32,
    pub is_ignition_on: bool,
    pub is_starter_engine_on: bool,
    pub is_engine_running: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CleanedSessionData {
    pub game_status: String,
    pub is_pitting: bool,
    pub is_in_pit_lane: bool,
    pub current_sector: i32,
    pub tyre_compound: String,
    pub normalized_track_position: f32,
    pub active_cars: i32,
    pub position: i32,
    pub car_coordinates: Option<Vector3f>,
    pub flag_type: String,
    pub wind_speed: f32,
    pub wind_direction: f32,
    pub fuel_estimated_laps: f32,
    pub track_grip: String,
    pub rain_intensity: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CleanedStaticData {
    pub max_rpm: i32,
    pub max_fuel: f32,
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
    pub laps: Vec<Lap>,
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
    pub source_path: String,
    pub values_hash: String,
    pub values: Vec<SetupValueWithoutId>,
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
