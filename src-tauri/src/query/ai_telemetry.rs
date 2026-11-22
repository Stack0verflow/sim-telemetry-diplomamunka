use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use flate2::read::GzDecoder;
use rusqlite::{Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::query::ai_statistics::{numeric_statistics, round_three};
use crate::{
    corner_maps::load_corner_map_record,
    structs::{AnalysisFeedback, AnalysisMetrics, CornerDefinition},
    telemetry::{
        find_timed_lap_telemetry_path,
        model::{FlagType, StoredTelemetrySample, WheelValues},
    },
};

/** Deadline for the telemetry operations in seconds. */
const TELEMETRY_DEADLINE: Duration = Duration::from_secs(2);
/** Maximum number of laps to consider for a session. */
const MAX_SESSION_LAPS: usize = 25;
/** Minimum number of telemetry samples required for analysis. */
const MIN_SAMPLES_COUNT: usize = 100;
/** Minimum telemetry coverage required for analysis. */
const MIN_TELEMETRY_COVERAGE: f64 = 0.8;
/** Maximum allowed coverage of flagged telemetry samples. */
const MAX_FLAGGED_COVERAGE: f64 = 0.05;

/** Threshold for detecting the braking onset (where braking starts). */
const BRAKING_ONSET_THRESHOLD: f64 = 0.08;
/** Threshold for detecting full throttle. */
const FULL_THROTTLE_THRESHOLD: f64 = 0.98;
/** Threshold for detecting no pedal input (coasting). */
const NO_PEDAL_THRESHOLD: f64 = 0.05;
/** Threshold for detecting throttle pickup (where throttle starts to be applied). */
const THROTTLE_PICKUP_THRESHOLD: f64 = 0.2;

#[derive(Debug)]
pub(crate) struct AiTelemetryError {
    pub code: &'static str,
    pub message: String,
    pub internal: bool,
}

impl AiTelemetryError {
    fn semantic(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            internal: false,
        }
    }
    fn internal(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            internal: true,
        }
    }
}

#[derive(Debug, Clone)]
struct LapContext {
    lap_id: String,
    session_id: String,
    layout_id: String,
    lap_number: i32,
    lap_time_ms: i32,
}

trait TelemetryAccess {
    fn corners(&self, layout_id: &str) -> Vec<CornerDefinition>;
    fn timed_lap_path(&self, lap_id: &str) -> Result<Option<PathBuf>, String>;
}

struct AppTelemetryAccess<'a>(&'a AppHandle);

impl TelemetryAccess for AppTelemetryAccess<'_> {
    /** Returns the corner definitions for the given layout. */
    fn corners(&self, layout_id: &str) -> Vec<CornerDefinition> {
        load_corner_map_record(self.0.clone())
            .unwrap_or_default()
            .remove(layout_id)
            .unwrap_or_default()
    }

    /** Returns the path to the timed lap telemetry file for the given lap ID, if available. */
    fn timed_lap_path(&self, lap_id: &str) -> Result<Option<PathBuf>, String> {
        find_timed_lap_telemetry_path(self.0, lap_id)
    }
}

#[derive(Debug, Clone, Serialize)]
struct RegionSummary {
    kind: &'static str,
    corner_number: Option<u32>,
    name: String,
    position_start: f64,
    position_end: f64,
    minimum_speed_kmh: Option<f64>,
    braking_onset_position: Option<f64>,
    maximum_brake: Option<f64>,
    throttle_pickup_position: Option<f64>,
    full_throttle_position: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
struct LapTelemetrySummary {
    lap_id: String,
    session_id: String,
    lap_number: i32,
    lap_time_ms: i32,
    sample_count: usize,
    coverage: f64,
    elapsed_ms: u64,
    minimum_speed_kmh: f64,
    average_speed_kmh: f64,
    maximum_speed_kmh: f64,
    full_throttle_percentage: f64,
    braking_percentage: f64,
    coasting_percentage: f64,
    braking_event_count: usize,
    fuel_start_liters: Option<f64>,
    fuel_end_liters: Option<f64>,
    fuel_used_liters: Option<f64>,
    gear_shift_count: Option<usize>,
    maximum_rpm: Option<i32>,
    tyre_temperature_c: Option<Value>,
    regions: Vec<RegionSummary>,
    missing_capabilities: Vec<&'static str>,
}

/**
 * Summarizes the telemetry data for a single lap.
 *
 * # Returns
 * The summarized telemetry data for the specified lap as a JSON value.
 */
pub(crate) fn summarize_lap(
    app: &AppHandle,
    conn: &Connection,
    lap_id: &str,
    cancellation: &CancellationToken,
) -> Result<Value, AiTelemetryError> {
    summarize_lap_with_access(&AppTelemetryAccess(app), conn, lap_id, cancellation)
}

/** Summarizes the telemetry data for a single lap with the given access. */
fn summarize_lap_with_access(
    access: &impl TelemetryAccess,
    conn: &Connection,
    lap_id: &str,
    cancellation: &CancellationToken,
) -> Result<Value, AiTelemetryError> {
    let deadline = Instant::now() + TELEMETRY_DEADLINE;
    let context = lap_context(conn, lap_id)?;
    let corners = access.corners(&context.layout_id);
    let summary = summarize_context(access, &context, &corners, cancellation, deadline)?;

    serde_json::to_value(summary)
        .map_err(|error| AiTelemetryError::internal("serialization_failed", error.to_string()))
}

/**
 * Compares the telemetry data for two laps.
 *
 * # Returns
 * The comparison of the two laps as a JSON value, or an `AiTelemetryError` if the comparison is invalid.
 */
pub(crate) fn compare_laps(
    app: &AppHandle,
    conn: &Connection,
    lap_ids: &[String],
    cancellation: &CancellationToken,
) -> Result<Value, AiTelemetryError> {
    compare_laps_with_access(&AppTelemetryAccess(app), conn, lap_ids, cancellation)
}

/** Compares the telemetry data for two laps with the given access. */
fn compare_laps_with_access(
    access: &impl TelemetryAccess,
    conn: &Connection,
    lap_ids: &[String],
    cancellation: &CancellationToken,
) -> Result<Value, AiTelemetryError> {
    if lap_ids.len() != 2 || lap_ids[0] == lap_ids[1] {
        return Err(AiTelemetryError::semantic(
            "invalid_comparison",
            "Exactly two unique lap IDs are required.",
        ));
    }

    let deadline = Instant::now() + TELEMETRY_DEADLINE;
    let first = lap_context(conn, &lap_ids[0])?;
    let second = lap_context(conn, &lap_ids[1])?;
    if first.layout_id != second.layout_id {
        return Err(AiTelemetryError::semantic(
            "incompatible_layouts",
            "Telemetry laps can only be compared on the same track layout.",
        ));
    }

    let corners = access.corners(&first.layout_id);
    let a = summarize_context(access, &first, &corners, cancellation, deadline)?;
    let b = summarize_context(access, &second, &corners, cancellation, deadline)?;
    let deltas = lap_comparison_deltas(&a, &b);

    Ok(json!({
        "laps":[a,b],
        "delta_second_minus_first":deltas
    }))
}

/**
 * Summarizes the telemetry data for the given session.
 *
 * # Returns
 * The summarized telemetry data as a JSON value, or an `AiTelemetryError` if the process fails.
 */
pub(crate) fn summarize_session(
    app: &AppHandle,
    conn: &Connection,
    session_id: &str,
    cancellation: &CancellationToken,
) -> Result<Value, AiTelemetryError> {
    summarize_session_with_access(&AppTelemetryAccess(app), conn, session_id, cancellation)
}

/** Summarizes the telemetry data for the given session with the specified access. */
fn summarize_session_with_access(
    access: &impl TelemetryAccess,
    conn: &Connection,
    session_id: &str,
    cancellation: &CancellationToken,
) -> Result<Value, AiTelemetryError> {
    let deadline = Instant::now() + TELEMETRY_DEADLINE;
    let (layout_id, metrics_json, feedback_json): (String, String, String) = conn
        .query_row(
            "SELECT layout_id,analysis_metrics,analysis_feedback FROM sessions WHERE id=?1",
            [session_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| AiTelemetryError::internal("database_error", error.to_string()))?
        .ok_or_else(|| {
            AiTelemetryError::semantic("session_not_found", "The requested session was not found.")
        })?;
    let mut statement=conn
        .prepare("SELECT id,session_id,lap_number,lap_time FROM laps WHERE session_id=?1 AND is_valid=1 AND lap_time>0 ORDER BY lap_number")
        .map_err(|error|AiTelemetryError::internal("database_error",error.to_string()))?;
    let eligible = statement
        .query_map([session_id], |row| {
            Ok(LapContext {
                lap_id: row.get(0)?,
                session_id: row.get(1)?,
                layout_id: layout_id.clone(),
                lap_number: row.get(2)?,
                lap_time_ms: row.get(3)?,
            })
        })
        .map_err(|error| AiTelemetryError::internal("database_error", error.to_string()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| AiTelemetryError::internal("database_error", error.to_string()))?;
    if eligible.is_empty() {
        return Err(AiTelemetryError::semantic(
            "telemetry_unavailable",
            "No valid timed laps are available for this session.",
        ));
    }

    let selected = select_session_laps(&eligible);
    let processed_lap_count = selected.len();
    let corners = access.corners(&layout_id);
    let mut summaries = Vec::new();
    let mut skipped = Vec::new();
    for context in selected {
        match summarize_context(access, context, &corners, cancellation, deadline) {
            Ok(value) => summaries.push(value),
            Err(error) if !error.internal => {
                skipped.push(json!({"lap_id":context.lap_id,"reason":error.message}))
            }
            Err(error) => return Err(error),
        }
    }
    if summaries.is_empty() {
        return Err(AiTelemetryError::semantic(
            "telemetry_unavailable",
            "No complete telemetry laps could be summarized.",
        ));
    }

    let analysis_metrics: Vec<AnalysisMetrics> =
        parse_analysis_collection(&metrics_json, "invalid_analysis_metrics", "metrics")?;
    let analysis_feedback: Vec<AnalysisFeedback> =
        parse_analysis_collection(&feedback_json, "invalid_analysis_feedback", "feedback")?;
    let lap_time_statistics = numeric_statistics(
        &summaries
            .iter()
            .map(|summary| f64::from(summary.lap_time_ms))
            .collect::<Vec<_>>(),
    )
    .expect("at least one telemetry lap was summarized");
    let aggregate = json!({
        "average_speed_kmh":mean(summaries.iter().map(|s|s.average_speed_kmh)),
        "average_full_throttle_percentage":mean(summaries.iter().map(|s|s.full_throttle_percentage)),
        "average_braking_percentage":mean(summaries.iter().map(|s|s.braking_percentage)),
        "average_coasting_percentage":mean(summaries.iter().map(|s|s.coasting_percentage)),
        "average_fuel_used_liters":mean_optional(summaries.iter().filter_map(|s|s.fuel_used_liters)),
        "median_lap_time_ms":lap_time_statistics.median,
        "lap_time_stddev_ms":lap_time_statistics.sample_standard_deviation,
        "lap_time_variation_percentage":lap_time_statistics.variation_percentage,
        "lap_time_consistency_score":lap_time_statistics.consistency_score
    });

    Ok(json!({
        "session_id":session_id,
        "eligible_lap_count":eligible.len(),
        "processed_lap_count":processed_lap_count,
        "summarized_lap_count":summaries.len(),
        "truncated":eligible.len()>processed_lap_count,
        "aggregate":aggregate,
        "laps":summaries,
        "skipped_laps":skipped,
        "analysis_metrics":analysis_metrics,
        "analysis_feedback":analysis_feedback
    }))
}

/** Parses a stored deterministic-analysis collection without silently discarding malformed data. */
fn parse_analysis_collection<T: DeserializeOwned>(
    value: &str,
    code: &'static str,
    collection_name: &str,
) -> Result<Vec<T>, AiTelemetryError> {
    serde_json::from_str(value).map_err(|_| {
        AiTelemetryError::semantic(
            code,
            format!("Stored session analysis {collection_name} could not be read."),
        )
    })
}

/** Returns the context for the given lap if it exists and is valid, or an `AiTelemetryError` otherwise. */
fn lap_context(conn: &Connection, lap_id: &str) -> Result<LapContext, AiTelemetryError> {
    conn.query_row(
        "SELECT l.id,l.session_id,s.layout_id,l.lap_number,l.lap_time FROM laps l JOIN sessions s ON s.id=l.session_id WHERE l.id=?1 AND l.is_valid=1 AND l.lap_time>0",
    [lap_id],|row|
        Ok(LapContext{
            lap_id:row.get(0)?,
            session_id:row.get(1)?,
            layout_id:row.get(2)?,
            lap_number:row.get(3)?,
            lap_time_ms:row.get(4)?
        })
    )
    .optional()
    .map_err(|error|AiTelemetryError::internal("database_error",error.to_string()))?
    .ok_or_else(||AiTelemetryError::semantic("lap_not_found","The requested valid timed lap was not found."))
}

/** Selects a subset of laps from a session, prioritizing the fastest lap and evenly spacing the remaining laps. */
fn select_session_laps(values: &[LapContext]) -> Vec<&LapContext> {
    if values.len() <= MAX_SESSION_LAPS {
        return values.iter().collect();
    }

    let fastest = values
        .iter()
        .enumerate()
        .min_by_key(|(_, lap)| lap.lap_time_ms)
        .map(|(i, _)| i)
        .unwrap();
    // insert the fastest lap first
    let mut indices = vec![fastest];
    // then insert evenly spaced laps across the session
    for slot in 0..MAX_SESSION_LAPS - 1 {
        let index = slot * (values.len() - 1) / (MAX_SESSION_LAPS - 2);
        if !indices.contains(&index) {
            indices.push(index);
        }
    }
    // fill in any remaining slots with the next available laps
    for index in 0..values.len() {
        if indices.len() >= MAX_SESSION_LAPS {
            break;
        }
        if !indices.contains(&index) {
            indices.push(index);
        }
    }
    indices.sort_unstable();

    indices
        .into_iter()
        .take(MAX_SESSION_LAPS)
        .map(|i| &values[i])
        .collect()
}

/** Summarizes the telemetry context for the given lap, extracting key metrics and region information. */
fn summarize_context(
    access: &impl TelemetryAccess,
    context: &LapContext,
    corners: &[CornerDefinition],
    cancellation: &CancellationToken,
    deadline: Instant,
) -> Result<LapTelemetrySummary, AiTelemetryError> {
    let path = access
        .timed_lap_path(&context.lap_id)
        .map_err(|error| AiTelemetryError::internal("telemetry_io_error", error))?
        .ok_or_else(|| {
            AiTelemetryError::semantic(
                "telemetry_unavailable",
                "Telemetry was not found for the requested lap.",
            )
        })?;
    let samples = read_samples(&path, cancellation, deadline)?;
    let coverage = validate_samples(&samples)?;
    let speeds = samples
        .iter()
        .map(|s| s.physics.speed as f64)
        .collect::<Vec<_>>();
    let throttle = samples
        .iter()
        .map(|s| s.physics.throttle as f64)
        .collect::<Vec<_>>();
    let brake = samples
        .iter()
        .map(|s| s.physics.brake as f64)
        .collect::<Vec<_>>();
    let fuel = samples
        .iter()
        .filter_map(|s| s.physics.fuel.map(f64::from))
        .collect::<Vec<_>>();
    let gears = samples
        .iter()
        .filter_map(|s| s.physics.gear)
        .collect::<Vec<_>>();
    let rpms = samples
        .iter()
        .filter_map(|s| s.physics.rpm)
        .collect::<Vec<_>>();
    let tyres = samples
        .iter()
        .filter_map(|s| s.physics.tyre_temps)
        .collect::<Vec<_>>();
    let braking_event_count = brake
        .windows(2)
        .filter(|pair| pair[0] < BRAKING_ONSET_THRESHOLD && pair[1] >= BRAKING_ONSET_THRESHOLD)
        .count();
    let gear_shift_count =
        (!gears.is_empty()).then(|| gears.windows(2).filter(|pair| pair[0] != pair[1]).count());
    let regions = if corners.is_empty() {
        detected_braking_regions(&samples)
    } else {
        corners
            .iter()
            .map(|corner| {
                region_summary(
                    &samples,
                    corner.start,
                    corner.end,
                    "corner",
                    Some(corner.number),
                    corner.name.clone(),
                )
            })
            .collect()
    };

    let mut missing = Vec::new();
    if fuel.is_empty() {
        missing.push("fuel");
    }
    if gears.is_empty() {
        missing.push("gear");
    }
    if rpms.is_empty() {
        missing.push("rpm");
    }
    if tyres.is_empty() {
        missing.push("tyre_temperatures");
    }
    if corners.is_empty() {
        missing.push("corner_map");
    }

    Ok(LapTelemetrySummary {
        lap_id: context.lap_id.clone(),
        session_id: context.session_id.clone(),
        lap_number: context.lap_number,
        lap_time_ms: context.lap_time_ms,
        sample_count: samples.len(),
        coverage,
        elapsed_ms: samples
            .iter()
            .map(|s| s.timestamp)
            .max()
            .unwrap_or(0)
            .saturating_sub(samples.iter().map(|s| s.timestamp).min().unwrap_or(0)),
        minimum_speed_kmh: speeds.iter().copied().fold(f64::INFINITY, f64::min),
        average_speed_kmh: mean(speeds.iter().copied()),
        maximum_speed_kmh: speeds.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        full_throttle_percentage: percentage(
            throttle
                .iter()
                .filter(|v| **v >= FULL_THROTTLE_THRESHOLD)
                .count(),
            samples.len(),
        ),
        braking_percentage: percentage(
            brake
                .iter()
                .filter(|v| **v >= BRAKING_ONSET_THRESHOLD)
                .count(),
            samples.len(),
        ),
        coasting_percentage: percentage(
            throttle
                .iter()
                .zip(&brake)
                .filter(|(t, b)| **t < NO_PEDAL_THRESHOLD && **b < NO_PEDAL_THRESHOLD)
                .count(),
            samples.len(),
        ),
        braking_event_count,
        fuel_start_liters: fuel.first().copied(),
        fuel_end_liters: fuel.last().copied(),
        fuel_used_liters: fuel.first().zip(fuel.last()).map(|(a, b)| (a - b).max(0.0)),
        gear_shift_count,
        maximum_rpm: rpms.into_iter().max(),
        tyre_temperature_c: tyre_summary(&tyres),
        regions,
        missing_capabilities: missing,
    })
}

/**
 * Validates the given telemetry samples, ensuring they meet minimum count, coverage and flag constraints.
 *
 * # Returns
 * The coverage of the telemetry samples, as a value between 0.0 and 1.0,
 * or an `AiTelemetryError` if the samples do not meet the required constraints.
 */
fn validate_samples(samples: &[StoredTelemetrySample]) -> Result<f64, AiTelemetryError> {
    if samples.len() < MIN_SAMPLES_COUNT {
        return Err(AiTelemetryError::semantic(
            "incomplete_telemetry",
            &format!(
                "Telemetry must contain at least {} valid samples.",
                MIN_SAMPLES_COUNT
            ),
        ));
    }

    let min_position = samples
        .iter()
        .map(|s| s.session.normalized_track_position as f64)
        .fold(f64::INFINITY, f64::min);
    let max_position = samples
        .iter()
        .map(|s| s.session.normalized_track_position as f64)
        .fold(f64::NEG_INFINITY, f64::max);
    let coverage = max_position - min_position;
    if coverage < MIN_TELEMETRY_COVERAGE {
        return Err(AiTelemetryError::semantic(
            "incomplete_telemetry",
            &format!(
                "Telemetry covers less than {}% of the lap.",
                (MIN_TELEMETRY_COVERAGE * 100.0) as usize
            ),
        ));
    }

    if samples.iter().any(|s| {
        s.session.is_pitting == Some(true)
            || s.session.is_in_pit_lane == Some(true)
            || s.physics.is_pit_limiter_on == Some(true)
    }) {
        return Err(AiTelemetryError::semantic(
            "incomparable_telemetry",
            "Pit-lane telemetry cannot be summarized as a timed lap.",
        ));
    }

    let flagged = samples
        .iter()
        .filter(|s| {
            !matches!(
                s.session.flag_type,
                None | Some(FlagType::NoFlag) | Some(FlagType::Green)
            )
        })
        .count();
    if flagged as f64 / samples.len() as f64 > MAX_FLAGGED_COVERAGE {
        return Err(AiTelemetryError::semantic(
            "incomparable_telemetry",
            &format!(
                "More than {}% of telemetry samples were recorded under flags.",
                (MAX_FLAGGED_COVERAGE * 100.0) as usize
            ),
        ));
    }

    Ok(coverage)
}

/**
 * Reads telemetry samples from the given file path.
 * Handles cancellation and timeout while reading the file,
 * and validates position and speed of each telemetry sample.
 *
 * # Returns
 * A vector of validated telemetry samples, or an `AiTelemetryError` if reading fails.
 */
fn read_samples(
    path: &Path,
    cancellation: &CancellationToken,
    deadline: Instant,
) -> Result<Vec<StoredTelemetrySample>, AiTelemetryError> {
    let file = File::open(path)
        .map_err(|error| AiTelemetryError::internal("telemetry_io_error", error.to_string()))?;
    let reader = BufReader::new(GzDecoder::new(file));
    let mut values = Vec::new();
    for (index, line) in reader.lines().enumerate() {
        if cancellation.is_cancelled() {
            return Err(AiTelemetryError::semantic(
                "cancelled",
                "Telemetry retrieval was cancelled.",
            ));
        }
        if Instant::now() >= deadline {
            return Err(AiTelemetryError::semantic(
                "telemetry_timeout",
                "Telemetry retrieval exceeded its timeout limit.",
            ));
        }

        let line = line
            .map_err(|error| AiTelemetryError::internal("telemetry_io_error", error.to_string()))?;
        if line.trim().is_empty() {
            continue;
        }

        let sample: StoredTelemetrySample = serde_json::from_str(&line).map_err(|error| {
            AiTelemetryError::semantic(
                "malformed_telemetry",
                format!("Telemetry line {} is malformed: {error}", index + 1),
            )
        })?;
        let position = sample.session.normalized_track_position;
        let speed = sample.physics.speed;
        if position.is_finite()
            && (0.0..=1.0).contains(&position)
            && speed.is_finite()
            && (0.0..=450.0).contains(&speed)
        {
            values.push(sample);
        }
    }

    Ok(values)
}

/** Summarizes a region of telemetry samples. */
fn region_summary(
    samples: &[StoredTelemetrySample],
    start: f64,
    end: f64,
    kind: &'static str,
    corner_number: Option<u32>,
    name: String,
) -> RegionSummary {
    let region = samples
        .iter()
        .filter(|s| {
            let pos = s.session.normalized_track_position as f64;
            pos >= start && pos <= end
        })
        .collect::<Vec<_>>();
    let min = region
        .iter()
        .map(|s| s.physics.speed as f64)
        .min_by(f64::total_cmp);
    let onset = region
        .iter()
        .find(|s| s.physics.brake >= BRAKING_ONSET_THRESHOLD as f32)
        .map(|s| s.session.normalized_track_position as f64);
    let max_brake = region
        .iter()
        .map(|s| s.physics.brake as f64)
        .max_by(f64::total_cmp);
    let min_index = region
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.physics.speed.total_cmp(&b.physics.speed))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let pickup = region
        .iter()
        .skip(min_index)
        .find(|s| s.physics.throttle >= THROTTLE_PICKUP_THRESHOLD as f32)
        .map(|s| s.session.normalized_track_position as f64);
    let full = region
        .iter()
        .skip(min_index)
        .find(|s| s.physics.throttle >= FULL_THROTTLE_THRESHOLD as f32)
        .map(|s| s.session.normalized_track_position as f64);

    RegionSummary {
        kind,
        corner_number,
        name,
        position_start: start,
        position_end: end,
        minimum_speed_kmh: min,
        braking_onset_position: onset,
        maximum_brake: max_brake,
        throttle_pickup_position: pickup,
        full_throttle_position: full,
    }
}

/** Detects regions of braking in the telemetry samples. */
fn detected_braking_regions(samples: &[StoredTelemetrySample]) -> Vec<RegionSummary> {
    let mut starts = Vec::new();
    let mut active = None;
    for sample in samples {
        let pos = sample.session.normalized_track_position as f64;
        if sample.physics.brake >= BRAKING_ONSET_THRESHOLD as f32 && active.is_none() {
            active = Some(pos);
        } else if sample.physics.brake < BRAKING_ONSET_THRESHOLD as f32 {
            if let Some(start) = active.take() {
                if pos > start {
                    starts.push((start, pos));
                }
            }
        }
    }

    starts
        .into_iter()
        .take(20)
        .enumerate()
        .map(|(i, (start, end))| {
            region_summary(
                samples,
                start,
                end,
                "detected_braking_zone",
                None,
                format!("Braking zone {}", i + 1),
            )
        })
        .collect()
}

/** Generates a summary of tyre values for each wheel. */
fn tyre_summary(values: &[WheelValues]) -> Option<Value> {
    if values.is_empty() {
        return None;
    }

    let wheel = |select: fn(&WheelValues) -> f32| {
        json!({
            "average":values.iter().map(select).map(f64::from).sum::<f64>() / values.len()as f64,
            "minimum":values.iter().map(select).map(f64::from).fold(f64::INFINITY,f64::min),
            "maximum":values.iter().map(select).map(f64::from).fold(f64::NEG_INFINITY,f64::max),
            "end":values.last().map(select)
        })
    };

    Some(json!({
        "front_left":wheel(|v|v.front_left),
        "front_right":wheel(|v|v.front_right),
        "rear_left":wheel(|v|v.rear_left),
        "rear_right":wheel(|v|v.rear_right)
    }))
}

/** Calculates the percentage of `value` relative to `total`. */
fn percentage(value: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        100.0 * value as f64 / total as f64
    }
}

/** Calculates the mean of the given values, returning 0.0 if the iterator is empty. */
fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let values = values.collect::<Vec<_>>();
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

/** Calculates the mean of the given values, returning `None` if the iterator is empty. */
fn mean_optional(values: impl Iterator<Item = f64>) -> Option<f64> {
    let values = values.collect::<Vec<_>>();
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/** Calculates the difference between two optional values, returning `None` if either is `None`. */
fn optional_delta(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    a.zip(b).map(|(a, b)| round_three(b - a))
}

/** Returns all backend-calculated numeric deltas between two lap summaries. */
fn lap_comparison_deltas(first: &LapTelemetrySummary, second: &LapTelemetrySummary) -> Value {
    json!({
        "lap_time_ms":i64::from(second.lap_time_ms)-i64::from(first.lap_time_ms),
        "sample_count":unsigned_delta(first.sample_count,second.sample_count),
        "coverage":round_three(second.coverage-first.coverage),
        "elapsed_ms":unsigned_delta(first.elapsed_ms,second.elapsed_ms),
        "minimum_speed_kmh":round_three(second.minimum_speed_kmh-first.minimum_speed_kmh),
        "average_speed_kmh":round_three(second.average_speed_kmh-first.average_speed_kmh),
        "maximum_speed_kmh":round_three(second.maximum_speed_kmh-first.maximum_speed_kmh),
        "full_throttle_percentage":round_three(second.full_throttle_percentage-first.full_throttle_percentage),
        "braking_percentage":round_three(second.braking_percentage-first.braking_percentage),
        "coasting_percentage":round_three(second.coasting_percentage-first.coasting_percentage),
        "braking_event_count":unsigned_delta(first.braking_event_count,second.braking_event_count),
        "fuel_start_liters":optional_delta(first.fuel_start_liters,second.fuel_start_liters),
        "fuel_end_liters":optional_delta(first.fuel_end_liters,second.fuel_end_liters),
        "fuel_used_liters":optional_delta(first.fuel_used_liters,second.fuel_used_liters),
        "gear_shift_count":optional_unsigned_delta(first.gear_shift_count,second.gear_shift_count),
        "maximum_rpm":first.maximum_rpm.zip(second.maximum_rpm).map(|(a,b)|i64::from(b)-i64::from(a)),
        "tyre_temperature_c":tyre_temperature_deltas(
            first.tyre_temperature_c.as_ref(),
            second.tyre_temperature_c.as_ref()
        ),
        "regions":region_comparison_deltas(&first.regions,&second.regions)
    })
}

/** Returns a signed second-minus-first delta for unsigned telemetry values. */
fn unsigned_delta<T>(first: T, second: T) -> Option<i64>
where
    T: TryInto<i64>,
{
    let first = first.try_into().ok()?;
    let second = second.try_into().ok()?;
    second.checked_sub(first)
}

/** Returns a signed delta when both optional unsigned values are available. */
fn optional_unsigned_delta<T>(first: Option<T>, second: Option<T>) -> Option<i64>
where
    T: TryInto<i64>,
{
    first
        .zip(second)
        .and_then(|(first, second)| unsigned_delta(first, second))
}

/** Returns wheel-by-wheel tyre-temperature deltas, or null when either lap lacks them. */
fn tyre_temperature_deltas(first: Option<&Value>, second: Option<&Value>) -> Value {
    let (Some(first), Some(second)) = (first, second) else {
        return Value::Null;
    };
    let wheel = |name: &str| {
        let delta = |field: &str| {
            optional_delta(
                first
                    .get(name)
                    .and_then(|value| value.get(field))
                    .and_then(Value::as_f64),
                second
                    .get(name)
                    .and_then(|value| value.get(field))
                    .and_then(Value::as_f64),
            )
        };
        json!({
            "average":delta("average"),
            "minimum":delta("minimum"),
            "maximum":delta("maximum"),
            "end":delta("end")
        })
    };

    json!({
        "front_left":wheel("front_left"),
        "front_right":wheel("front_right"),
        "rear_left":wheel("rear_left"),
        "rear_right":wheel("rear_right")
    })
}

/** Returns aligned per-corner or detected-region deltas for the regions present in both laps. */
fn region_comparison_deltas(first: &[RegionSummary], second: &[RegionSummary]) -> Value {
    let items = first
        .iter()
        .zip(second)
        .enumerate()
        .map(|(index, (first, second))| {
            json!({
                "region_index":index+1,
                "kind":first.kind,
                "corner_number":first.corner_number,
                "name":first.name,
                "position_start":round_three(second.position_start-first.position_start),
                "position_end":round_three(second.position_end-first.position_end),
                "minimum_speed_kmh":optional_delta(first.minimum_speed_kmh,second.minimum_speed_kmh),
                "braking_onset_position":optional_delta(first.braking_onset_position,second.braking_onset_position),
                "maximum_brake":optional_delta(first.maximum_brake,second.maximum_brake),
                "throttle_pickup_position":optional_delta(first.throttle_pickup_position,second.throttle_pickup_position),
                "full_throttle_position":optional_delta(first.full_throttle_position,second.full_throttle_position)
            })
        })
        .collect::<Vec<_>>();

    json!({
        "first_region_count":first.len(),
        "second_region_count":second.len(),
        "compared_region_count":items.len(),
        "items":items
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{
        sessions::save_session,
        test_support::{database_with_connection, make_lap, make_session},
    };
    use flate2::{write::GzEncoder, Compression};
    use std::collections::HashMap;
    use std::io::Write;
    use uuid::Uuid;

    /** Returns a vector of complete telemetry samples based on the fixture JSON file. */
    fn complete_samples() -> Vec<StoredTelemetrySample> {
        let sample: StoredTelemetrySample = serde_json::from_str(include_str!(
            "../telemetry/fixtures/acc_stored_sample.jsonl"
        ))
        .unwrap();
        (0..100)
            .map(|index| {
                let mut value = sample.clone();
                value.session.normalized_track_position = index as f32 / 99.0;
                value.timestamp = index * 1_000;
                value.session.flag_type = Some(FlagType::NoFlag);
                value
            })
            .collect()
    }

    /** Writes gzip-compressed JSONL test data and returns its temporary path. */
    fn compressed_lines(lines: &[String]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "sim-telemetry-ai-telemetry-{}.jsonl.gz",
            Uuid::new_v4()
        ));
        let file = File::create(&path).unwrap();
        let mut encoder = GzEncoder::new(file, Compression::default());
        for line in lines {
            writeln!(encoder, "{line}").unwrap();
        }
        encoder.finish().unwrap();
        path
    }

    struct TestTelemetryAccess {
        paths: HashMap<String, PathBuf>,
    }

    impl TelemetryAccess for TestTelemetryAccess {
        /** Returns an empty vector of corner definitions, this function is not used in the tests. */
        fn corners(&self, _layout_id: &str) -> Vec<CornerDefinition> {
            Vec::new()
        }

        /** Returns the path to the timed lap telemetry file for the given lap ID, if available. */
        fn timed_lap_path(&self, lap_id: &str) -> Result<Option<PathBuf>, String> {
            Ok(self.paths.get(lap_id).cloned())
        }
    }

    #[test]
    fn telemetry_facade_queries_database_and_summarizes_real_gzip_laps() {
        let mut connection = database_with_connection();
        let mut session = make_session("telemetry-session", "2026-01-01T00:10:00Z");
        let first_lap = make_lap("telemetry-lap-1", &session.id);
        let mut second_lap = make_lap("telemetry-lap-2", &session.id);
        second_lap.lap_number = 2;
        second_lap.lap_time = 91_000;
        session.laps = vec![first_lap, second_lap];
        save_session(&mut connection, session).unwrap();

        let first_samples = complete_samples();
        let mut second_samples = complete_samples();
        for sample in &mut second_samples {
            sample.physics.speed += 5.0;
        }
        let first_path = compressed_lines(
            &first_samples
                .iter()
                .map(|sample| serde_json::to_string(sample).unwrap())
                .collect::<Vec<_>>(),
        );
        let second_path = compressed_lines(
            &second_samples
                .iter()
                .map(|sample| serde_json::to_string(sample).unwrap())
                .collect::<Vec<_>>(),
        );
        let access = TestTelemetryAccess {
            paths: HashMap::from([
                ("telemetry-lap-1".to_string(), first_path.clone()),
                ("telemetry-lap-2".to_string(), second_path.clone()),
            ]),
        };
        let cancellation = CancellationToken::new();

        let lap = summarize_lap_with_access(&access, &connection, "telemetry-lap-1", &cancellation)
            .unwrap();
        assert_eq!(lap["lap_id"], "telemetry-lap-1");
        assert_eq!(lap["sample_count"], 100);

        let comparison = compare_laps_with_access(
            &access,
            &connection,
            &["telemetry-lap-1".into(), "telemetry-lap-2".into()],
            &cancellation,
        )
        .unwrap();
        assert_eq!(comparison["laps"].as_array().unwrap().len(), 2);
        assert_eq!(comparison["delta_second_minus_first"]["lap_time_ms"], 1_000);
        assert_eq!(
            comparison["delta_second_minus_first"]["average_speed_kmh"],
            5.0
        );

        let session =
            summarize_session_with_access(&access, &connection, "telemetry-session", &cancellation)
                .unwrap();
        assert_eq!(session["eligible_lap_count"], 2);
        assert_eq!(session["summarized_lap_count"], 2);
        assert_eq!(session["skipped_laps"].as_array().unwrap().len(), 0);

        std::fs::remove_file(first_path).unwrap();
        std::fs::remove_file(second_path).unwrap();
    }

    #[test]
    fn session_lap_selection_keeps_fastest_and_is_bounded() {
        let values = (0..40)
            .map(|i| LapContext {
                lap_id: format!("l{i}"),
                session_id: "s".into(),
                layout_id: "x".into(),
                lap_number: i,
                lap_time_ms: 100000 - i,
            })
            .collect::<Vec<_>>();
        let selected = select_session_laps(&values);
        assert_eq!(selected.len(), 25);
        assert!(selected.iter().any(|lap| lap.lap_id == "l39"));
    }

    #[test]
    fn telemetry_validation_enforces_completeness_pits_and_flags() {
        let samples = complete_samples();
        assert_eq!(validate_samples(&samples).unwrap(), 1.0);
        assert_eq!(
            validate_samples(&samples[..99]).unwrap_err().code,
            "incomplete_telemetry"
        );

        let mut incomplete = samples.clone();
        for sample in &mut incomplete {
            sample.session.normalized_track_position = 0.2;
        }
        assert_eq!(
            validate_samples(&incomplete).unwrap_err().code,
            "incomplete_telemetry"
        );

        let mut pit = samples.clone();
        pit[50].session.is_pitting = Some(true);
        assert_eq!(
            validate_samples(&pit).unwrap_err().code,
            "incomparable_telemetry"
        );

        let mut flagged = samples;
        for sample in &mut flagged[..6] {
            sample.session.flag_type = Some(FlagType::Yellow);
        }
        assert_eq!(
            validate_samples(&flagged).unwrap_err().code,
            "incomparable_telemetry"
        );
    }

    #[test]
    fn telemetry_validation_accepts_flag_boundary_and_rejects_every_pit_signal() {
        let mut flagged = complete_samples();
        for sample in &mut flagged[..5] {
            sample.session.flag_type = Some(FlagType::Yellow);
        }
        assert!(validate_samples(&flagged).is_ok());

        let mut pitting = complete_samples();
        pitting[0].session.is_pitting = Some(true);
        assert_eq!(
            validate_samples(&pitting).unwrap_err().code,
            "incomparable_telemetry"
        );

        let mut pit_lane = complete_samples();
        pit_lane[0].session.is_in_pit_lane = Some(true);
        assert_eq!(
            validate_samples(&pit_lane).unwrap_err().code,
            "incomparable_telemetry"
        );

        let mut pit_limiter = complete_samples();
        pit_limiter[0].physics.is_pit_limiter_on = Some(true);
        assert_eq!(
            validate_samples(&pit_limiter).unwrap_err().code,
            "incomparable_telemetry"
        );
    }

    #[test]
    fn fallback_regions_detect_separate_braking_zones() {
        let mut samples = complete_samples();
        for sample in &mut samples {
            sample.physics.brake = 0.0;
        }
        for sample in &mut samples[10..15] {
            sample.physics.brake = 0.5;
        }
        for sample in &mut samples[40..50] {
            sample.physics.brake = 0.7;
        }

        let regions = detected_braking_regions(&samples);
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].kind, "detected_braking_zone");
        assert_eq!(regions[0].name, "Braking zone 1");
        assert_eq!(regions[1].name, "Braking zone 2");
        assert!(regions[0].position_end < regions[1].position_start);
        assert_eq!(regions[0].maximum_brake, Some(0.5));
        assert!((regions[1].maximum_brake.unwrap() - 0.7).abs() < 1e-6);
    }

    #[test]
    fn compressed_reader_reports_malformed_cancelled_and_timed_out_inputs() {
        let path = compressed_lines(&["{}".into()]);

        let malformed = read_samples(
            &path,
            &CancellationToken::new(),
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap_err();
        assert_eq!(malformed.code, "malformed_telemetry");
        assert!(malformed.message.contains("line 1"));

        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert_eq!(
            read_samples(&path, &cancelled, Instant::now() + Duration::from_secs(1))
                .unwrap_err()
                .code,
            "cancelled"
        );
        assert_eq!(
            read_samples(&path, &CancellationToken::new(), Instant::now())
                .unwrap_err()
                .code,
            "telemetry_timeout"
        );

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn compressed_reader_drops_out_of_range_samples() {
        let valid = complete_samples().remove(0);
        let mut invalid_speed = valid.clone();
        invalid_speed.physics.speed = 451.0;
        let mut invalid_position = valid.clone();
        invalid_position.session.normalized_track_position = 1.1;
        let path = compressed_lines(&[
            serde_json::to_string(&valid).unwrap(),
            serde_json::to_string(&invalid_speed).unwrap(),
            serde_json::to_string(&invalid_position).unwrap(),
        ]);

        let samples = read_samples(
            &path,
            &CancellationToken::new(),
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].timestamp, valid.timestamp);

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn corner_summary_returns_only_derived_values() {
        let samples = complete_samples();
        let region = region_summary(&samples, 0.2, 0.8, "corner", Some(1), "Turn 1".into());
        assert_eq!(region.corner_number, Some(1));
        assert!(region.minimum_speed_kmh.is_some());
        assert!((0.2..=0.8).contains(&region.braking_onset_position.unwrap()));
    }

    #[test]
    fn lap_comparison_calculates_optional_tyre_and_region_deltas_in_backend() {
        let first = LapTelemetrySummary {
            lap_id: "first".into(),
            session_id: "session".into(),
            lap_number: 1,
            lap_time_ms: 90000,
            sample_count: 100,
            coverage: 0.8,
            elapsed_ms: 90000,
            minimum_speed_kmh: 70.0,
            average_speed_kmh: 140.0,
            maximum_speed_kmh: 250.0,
            full_throttle_percentage: 50.0,
            braking_percentage: 20.0,
            coasting_percentage: 10.0,
            braking_event_count: 8,
            fuel_start_liters: Some(50.0),
            fuel_end_liters: Some(47.0),
            fuel_used_liters: Some(3.0),
            gear_shift_count: Some(10),
            maximum_rpm: Some(8_000),
            tyre_temperature_c: Some(json!({
                "front_left":{"average":80.0,"minimum":70.0,"maximum":90.0,"end":85.0},
                "front_right":{"average":81.0,"minimum":71.0,"maximum":91.0,"end":86.0},
                "rear_left":{"average":82.0,"minimum":72.0,"maximum":92.0,"end":87.0},
                "rear_right":{"average":83.0,"minimum":73.0,"maximum":93.0,"end":88.0}
            })),
            regions: vec![RegionSummary {
                kind: "corner",
                corner_number: Some(1),
                name: "Turn 1".into(),
                position_start: 0.1,
                position_end: 0.2,
                minimum_speed_kmh: Some(80.0),
                braking_onset_position: Some(0.12),
                maximum_brake: Some(0.8),
                throttle_pickup_position: Some(0.17),
                full_throttle_position: Some(0.19),
            }],
            missing_capabilities: vec![],
        };
        let mut second = first.clone();
        second.lap_time_ms = 91000;
        second.sample_count = 105;
        second.minimum_speed_kmh = 72.0;
        second.braking_event_count = 7;
        second.gear_shift_count = Some(12);
        second.maximum_rpm = Some(8100);
        second.tyre_temperature_c.as_mut().unwrap()["front_left"]["average"] = json!(82.0);
        second.regions[0].braking_onset_position = Some(0.14);

        let deltas = lap_comparison_deltas(&first, &second);
        assert_eq!(deltas["lap_time_ms"], 1000);
        assert_eq!(deltas["sample_count"], 5);
        assert_eq!(deltas["minimum_speed_kmh"], 2.0);
        assert_eq!(deltas["braking_event_count"], -1);
        assert_eq!(deltas["gear_shift_count"], 2);
        assert_eq!(deltas["maximum_rpm"], 100);
        assert_eq!(deltas["tyre_temperature_c"]["front_left"]["average"], 2.0);
        assert_eq!(
            deltas["regions"]["items"][0]["braking_onset_position"],
            0.02
        );

        second.gear_shift_count = None;
        assert!(lap_comparison_deltas(&first, &second)["gear_shift_count"].is_null());
    }

    #[test]
    fn malformed_stored_analysis_is_reported_instead_of_silently_omitted() {
        let metrics = parse_analysis_collection::<AnalysisMetrics>(
            "not-json",
            "invalid_analysis_metrics",
            "metrics",
        )
        .unwrap_err();
        assert_eq!(metrics.code, "invalid_analysis_metrics");
        assert!(!metrics.internal);

        let feedback = parse_analysis_collection::<AnalysisFeedback>(
            "{}",
            "invalid_analysis_feedback",
            "feedback",
        )
        .unwrap_err();
        assert_eq!(feedback.code, "invalid_analysis_feedback");
        assert!(!feedback.internal);
    }
}
