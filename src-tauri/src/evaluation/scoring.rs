use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    artifacts::sha256_bytes, EvaluationCaseSet, EvaluationExpectation, EvaluationFixtureSet,
};
use crate::{
    local_ai::prompts::{ChatDatasetV2, ChatStructuredQueryV2},
    query::ai_data,
};

/** Stores one automatic score row per model output. */
pub(super) const AUTOMATIC_SCORES_FILE_NAME: &str = "automatic-scores.csv";
/** Stores randomized outputs without model identities. */
pub(super) const BLINDED_OUTPUTS_FILE_NAME: &str = "blinded-outputs.csv";
/** Stores the private blind-ID to model mapping. */
pub(super) const BLIND_MAP_FILE_NAME: &str = "blind-map.json";
/** Stores the editable blinded human-rating sheet. */
pub(super) const HUMAN_RATINGS_FILE_NAME: &str = "human-ratings.csv";
/** Stores ratings joined to models after finalization. */
pub(super) const HUMAN_SCORES_FILE_NAME: &str = "human-scores.csv";
/** Stores automatic and finalized human aggregates. */
pub(super) const SUMMARY_FILE_NAME: &str = "summary.csv";

/** Identifies grounded text cases. */
const GROUNDED_CHAT: &str = "grounded_chat";
/** Identifies router-selection cases. */
const TOOL_ROUTING: &str = "tool_routing";
/** Identifies structured query-planning cases. */
const QUERY_PLANNING: &str = "query_planning_retrieval";
/** Identifies the frozen deterministic fact matcher. */
const LEXICAL_MATCH_METHOD: &str = "normalized_significant_token_presence_v1";

/** Contains the raw fields required by automatic and human scoring. */
#[derive(Debug, Deserialize)]
struct RawEvaluationRecord {
    case_id: String,
    category: String,
    difficulty: String,
    fixture_id: String,
    expected: EvaluationExpectation,
    model_id: String,
    model_revision: String,
    model_sha256: String,
    attempt: u32,
    status: String,
    output: Option<String>,
    parsed_output: Option<Value>,
    generation_duration_ms: Option<u64>,
    load_duration_ms: Option<u64>,
    completion_tokens: Option<u32>,
    #[serde(default)]
    maximum_output_tokens: Option<u32>,
    tokens_per_second: Option<f64>,
    cold_start: Option<bool>,
    #[serde(default)]
    process_memory_bytes: Option<u64>,
}

/** Contains the automatic measurements calculated for one raw record. */
#[derive(Debug)]
struct AutomaticScore {
    record_index: usize,
    schema_success: Option<bool>,
    routing_correct: Option<bool>,
    dataset_correct: Option<bool>,
    query_plan_valid: Option<bool>,
    required_facts_covered: Option<usize>,
    required_facts_total: Option<usize>,
    forbidden_claim_matches: Option<usize>,
    failure: bool,
    truncated: Option<bool>,
}

/** Contains the private mapping that must remain hidden from raters. */
#[derive(Debug, Serialize, Deserialize)]
struct BlindMap {
    schema_version: u32,
    warning: String,
    entries: Vec<BlindMapEntry>,
}

/** Maps one opaque output ID to its model and case provenance. */
#[derive(Debug, Serialize, Deserialize)]
struct BlindMapEntry {
    blind_id: String,
    model_id: String,
    model_revision: String,
    model_sha256: String,
    case_id: String,
    category: String,
    difficulty: String,
    attempt: u32,
    output_sha256: String,
}

/** Carries one output while its stable randomized order is calculated. */
#[derive(Debug)]
struct BlindCandidate {
    sort_key: String,
    record_index: usize,
}

/** Contains one completed or pending human-rating row. */
#[derive(Debug)]
struct RatingRow {
    blind_id: String,
    rater_1_score: Option<u8>,
    rater_1_notes: String,
    rater_2_score: Option<u8>,
    rater_2_notes: String,
}

/** Contains one normalized aggregate metric row. */
#[derive(Debug)]
struct SummaryRow {
    scope: String,
    model_id: String,
    category: String,
    metric: String,
    value: String,
    numerator: String,
    denominator: String,
}

/**
 * Creates all automatic and blinded scoring artifacts for a completed raw run.
 *
 * # Returns
 * The list of generated scoring artifact file names, or an error if the artifacts could not be created.
 */
pub(super) fn generate_scoring_artifacts(
    run_directory: &Path,
    case_set: &EvaluationCaseSet,
    fixture_set: &EvaluationFixtureSet,
) -> Result<Vec<&'static str>, String> {
    let records = read_raw_records(&run_directory.join("raw-results.jsonl"))?;
    if records.is_empty() {
        return Err("cannot score an evaluation run with no raw records".to_string());
    }

    let scores = records
        .iter()
        .enumerate()
        .map(|(index, record)| score_record(index, record))
        .collect::<Vec<_>>();
    let (blinded_outputs, blind_map, human_ratings) =
        build_blinded_artifacts(&records, case_set, fixture_set)?;

    write_new_file(
        &run_directory.join(AUTOMATIC_SCORES_FILE_NAME),
        &automatic_scores_csv(&records, &scores),
    )?;
    write_new_file(
        &run_directory.join(BLINDED_OUTPUTS_FILE_NAME),
        &blinded_outputs,
    )?;
    write_new_json(&run_directory.join(BLIND_MAP_FILE_NAME), &blind_map)?;
    write_new_file(&run_directory.join(HUMAN_RATINGS_FILE_NAME), &human_ratings)?;
    write_new_file(
        &run_directory.join(SUMMARY_FILE_NAME),
        &summary_csv(&records, &scores),
    )?;

    Ok(vec![
        AUTOMATIC_SCORES_FILE_NAME,
        BLINDED_OUTPUTS_FILE_NAME,
        BLIND_MAP_FILE_NAME,
        HUMAN_RATINGS_FILE_NAME,
        SUMMARY_FILE_NAME,
    ])
}

/** Validates completed ratings and only then joins them to the private blind map. */
pub(super) fn finalize_human_ratings(run_directory: &Path) -> Result<(), String> {
    let ratings_path = run_directory.join(HUMAN_RATINGS_FILE_NAME);
    let ratings = parse_ratings(&ratings_path)?;
    if ratings.is_empty() {
        return Err("human-ratings.csv contains no rating rows".to_string());
    }

    let missing = ratings
        .iter()
        .filter(|rating| rating.rater_1_score.is_none())
        .map(|rating| rating.blind_id.as_str())
        .take(8)
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(format!(
            "primary scoring is incomplete; missing a 1-3 score for {}{}",
            missing.join(", "),
            if ratings
                .iter()
                .filter(|rating| rating.rater_1_score.is_none())
                .count()
                > missing.len()
            {
                ", ..."
            } else {
                ""
            }
        ));
    }

    let paired_count = ratings
        .iter()
        .filter(|rating| rating.rater_2_score.is_some())
        .count();
    if paired_count > 0 && ratio(paired_count, ratings.len()) < 0.25 {
        return Err(format!(
            "secondary ratings cover {paired_count}/{} outputs; either leave all secondary scores blank or rate at least 25% of the outputs",
            ratings.len()
        ));
    }

    // the private map is deliberately not opened until primary scoring is complete
    let blind_map_path = run_directory.join(BLIND_MAP_FILE_NAME);
    let blind_map: BlindMap = serde_json::from_slice(
        &fs::read(&blind_map_path)
            .map_err(|error| format!("failed to read '{}': {error}", blind_map_path.display()))?,
    )
    .map_err(|error| format!("invalid blind map '{}': {error}", blind_map_path.display()))?;
    let map = blind_map
        .entries
        .iter()
        .map(|entry| (entry.blind_id.as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    if ratings.len() != map.len() {
        return Err(format!(
            "rating row count {} does not match blind-map entry count {}",
            ratings.len(),
            map.len()
        ));
    }

    let mut seen = BTreeSet::new();
    for rating in &ratings {
        if !seen.insert(rating.blind_id.as_str()) {
            return Err(format!("duplicate rating row for {}", rating.blind_id));
        }
        if !map.contains_key(rating.blind_id.as_str()) {
            return Err(format!(
                "rating contains unknown blind ID {}",
                rating.blind_id
            ));
        }
    }

    let merged = human_scores_csv(&ratings, &map);
    write_new_file(&run_directory.join(HUMAN_SCORES_FILE_NAME), &merged)?;
    append_human_summary(run_directory, &ratings, &map)?;
    update_manifest_after_ratings(run_directory)?;

    Ok(())
}

/** Reads and deserializes raw evaluation records from a JSON file. */
fn read_raw_records(path: &Path) -> Result<Vec<RawEvaluationRecord>, String> {
    let content = fs::read_to_string(path)
        .map_err(|error| format!("failed to read raw results '{}': {error}", path.display()))?;
    content
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line).map_err(|error| {
                format!(
                    "invalid raw result at '{}', line {}: {error}",
                    path.display(),
                    index + 1
                )
            })
        })
        .collect()
}

/**
 * Scores a single raw evaluation record automatically based on its category and expected outputs.
 */
fn score_record(record_index: usize, record: &RawEvaluationRecord) -> AutomaticScore {
    let structured = record.category != GROUNDED_CHAT;
    let schema_success = structured.then_some(record.parsed_output.is_some());
    let routing_correct = (record.category == TOOL_ROUTING).then(|| {
        record
            .parsed_output
            .as_ref()
            .and_then(|value| value.get("action"))
            .and_then(Value::as_str)
            == record.expected.expected_action.as_deref()
    });
    let dataset_correct = (record.category == TOOL_ROUTING
        && record.expected.expected_dataset.is_some())
    .then(|| {
        record
            .parsed_output
            .as_ref()
            .and_then(|value| value.get("dataset"))
            .and_then(Value::as_str)
            == record.expected.expected_dataset.as_deref()
    });
    let query_plan_valid = (record.category == QUERY_PLANNING).then(|| {
        let Some(dataset) = record
            .expected
            .expected_dataset
            .as_deref()
            .and_then(parse_dataset)
        else {
            return false;
        };
        let Some(value) = record.parsed_output.clone() else {
            return false;
        };
        let Ok(query) = serde_json::from_value::<ChatStructuredQueryV2>(value) else {
            return false;
        };
        ai_data::validate_evaluation_query(dataset, &query).is_ok()
    });

    let output = record.output.as_deref().unwrap_or_default();
    let required_facts_covered = Some(
        record
            .expected
            .required_facts
            .iter()
            .filter(|fact| lexical_match(output, fact))
            .count(),
    );
    let required_facts_total = Some(record.expected.required_facts.len());
    let forbidden_claim_matches = Some(
        record
            .expected
            .forbidden_claims
            .iter()
            .filter(|claim| lexical_match(output, claim))
            .count(),
    );
    let truncated = record
        .completion_tokens
        .zip(record.maximum_output_tokens)
        .map(|(actual, limit)| actual >= limit);

    AutomaticScore {
        record_index,
        schema_success,
        routing_correct,
        dataset_correct,
        query_plan_valid,
        required_facts_covered,
        required_facts_total,
        forbidden_claim_matches,
        failure: record.status != "completed",
        truncated,
    }
}

/** Parses a dataset string into a `ChatDatasetV2` object. Returns `None` if parsing fails. */
fn parse_dataset(value: &str) -> Option<ChatDatasetV2> {
    serde_json::from_value(Value::String(value.to_string())).ok()
}

/**
 * Generates a CSV string containing automatic scores for the given raw evaluation records.
 *
 * # Returns
 * The generated CSV string.
 */
fn automatic_scores_csv(records: &[RawEvaluationRecord], scores: &[AutomaticScore]) -> String {
    let mut csv = String::new();
    push_csv_row(
        &mut csv,
        &[
            "case_id",
            "model_id",
            "category",
            "difficulty",
            "attempt",
            "status",
            "schema_success",
            "routing_correct",
            "dataset_correct",
            "query_plan_valid",
            "required_facts_covered",
            "required_facts_total",
            "required_fact_coverage",
            "forbidden_claim_matches",
            "lexical_match_method",
            "failure",
            "truncated",
            "maximum_output_tokens",
            "generation_duration_ms",
            "tokens_per_second",
            "cold_load_duration_ms",
            "process_memory_bytes",
        ],
    );
    for score in scores {
        let record = &records[score.record_index];
        let coverage = score
            .required_facts_covered
            .zip(score.required_facts_total)
            .and_then(|(covered, total)| (total > 0).then(|| ratio(covered, total)));
        push_csv_row_owned(
            &mut csv,
            vec![
                record.case_id.clone(),
                record.model_id.clone(),
                record.category.clone(),
                record.difficulty.clone(),
                record.attempt.to_string(),
                record.status.clone(),
                optional_bool(score.schema_success),
                optional_bool(score.routing_correct),
                optional_bool(score.dataset_correct),
                optional_bool(score.query_plan_valid),
                optional_usize(score.required_facts_covered),
                optional_usize(score.required_facts_total),
                coverage.map(format_float).unwrap_or_default(),
                optional_usize(score.forbidden_claim_matches),
                score
                    .required_facts_total
                    .map(|_| LEXICAL_MATCH_METHOD.to_string())
                    .unwrap_or_default(),
                score.failure.to_string(),
                optional_bool(score.truncated),
                record
                    .maximum_output_tokens
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                record
                    .generation_duration_ms
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                record
                    .tokens_per_second
                    .map(format_float)
                    .unwrap_or_default(),
                record
                    .cold_start
                    .filter(|cold| *cold)
                    .and(record.load_duration_ms)
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                record
                    .process_memory_bytes
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
            ],
        );
    }

    csv
}

/**
 * Creates blinded CSV artifacts for human evaluation, including the main evaluation CSV, a blind map and a ratings CSV.
 */
fn build_blinded_artifacts(
    records: &[RawEvaluationRecord],
    case_set: &EvaluationCaseSet,
    fixture_set: &EvaluationFixtureSet,
) -> Result<(String, BlindMap, String), String> {
    let mut candidates = records
        .iter()
        .enumerate()
        .filter(|(_, record)| is_human_scored_category(&record.category))
        .map(|(record_index, record)| BlindCandidate {
            sort_key: sha256_bytes(
                format!(
                    "{}:{}:{}:{}:{}",
                    record.model_sha256,
                    record.case_id,
                    record.attempt,
                    record.status,
                    record.output.as_deref().unwrap_or_default()
                )
                .as_bytes(),
            ),
            record_index,
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| left.sort_key.cmp(&right.sort_key));

    let width = candidates.len().to_string().len().max(3);
    let mut outputs = String::new();
    push_csv_row(
        &mut outputs,
        &[
            "blind_id",
            "case_id",
            "category",
            "difficulty",
            "attempt",
            "input_json",
            "fixture_id",
            "fixture_kind",
            "fixture_data_json",
            "required_facts_json",
            "forbidden_claims_json",
            "output",
        ],
    );
    let mut ratings = String::new();
    push_csv_row(
        &mut ratings,
        &[
            "blind_id",
            "rater_1_score",
            "rater_1_notes",
            "rater_2_score",
            "rater_2_notes",
        ],
    );

    let mut entries = Vec::with_capacity(candidates.len());
    for (index, candidate) in candidates.iter().enumerate() {
        let blind_id = format!("B{:0width$}", index + 1);
        let record = &records[candidate.record_index];
        let case = case_set
            .cases
            .iter()
            .find(|case| case.id == record.case_id)
            .ok_or_else(|| format!("raw result references unknown case {}", record.case_id))?;
        let fixture = fixture_set
            .fixtures
            .iter()
            .find(|fixture| fixture.id == record.fixture_id)
            .ok_or_else(|| {
                format!(
                    "raw result {} references unknown fixture {}",
                    record.case_id, record.fixture_id
                )
            })?;
        let rendered_output = record
            .output
            .clone()
            .unwrap_or_else(|| format!("[No output: {}]", record.status));
        push_csv_row_owned(
            &mut outputs,
            vec![
                blind_id.clone(),
                record.case_id.clone(),
                record.category.clone(),
                record.difficulty.clone(),
                record.attempt.to_string(),
                serde_json::to_string(&case.input)
                    .map_err(|error| format!("failed to serialize case input: {error}"))?,
                fixture.id.clone(),
                fixture.kind.clone(),
                serde_json::to_string(&fixture.data)
                    .map_err(|error| format!("failed to serialize fixture data: {error}"))?,
                serde_json::to_string(&record.expected.required_facts)
                    .map_err(|error| format!("failed to serialize required facts: {error}"))?,
                serde_json::to_string(&record.expected.forbidden_claims)
                    .map_err(|error| format!("failed to serialize forbidden claims: {error}"))?,
                rendered_output.clone(),
            ],
        );
        push_csv_row_owned(
            &mut ratings,
            vec![
                blind_id.clone(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
        );
        entries.push(BlindMapEntry {
            blind_id,
            model_id: record.model_id.clone(),
            model_revision: record.model_revision.clone(),
            model_sha256: record.model_sha256.clone(),
            case_id: record.case_id.clone(),
            category: record.category.clone(),
            difficulty: record.difficulty.clone(),
            attempt: record.attempt,
            output_sha256: sha256_bytes(rendered_output.as_bytes()),
        });
    }

    Ok((
        outputs,
        BlindMap {
            schema_version: 1,
            warning: "Keep this file hidden from raters until every primary rating is complete."
                .to_string(),
            entries,
        },
        ratings,
    ))
}

/**
 * Generates a summary CSV for the given raw evaluation records and their automatic scores.
 *
 * # Returns
 * The generated summary CSV string.
 */
fn summary_csv(records: &[RawEvaluationRecord], scores: &[AutomaticScore]) -> String {
    let mut groups = BTreeSet::new();
    for record in records {
        groups.insert((record.model_id.clone(), record.category.clone()));
        groups.insert((record.model_id.clone(), "all".to_string()));
    }
    groups.insert(("all".to_string(), "all".to_string()));

    let mut rows = Vec::new();
    for (model_id, category) in groups {
        let selected = scores
            .iter()
            .filter(|score| {
                let record = &records[score.record_index];
                (model_id == "all" || record.model_id == model_id)
                    && (category == "all" || record.category == category)
            })
            .collect::<Vec<_>>();
        let scope = if model_id == "all" {
            "overall"
        } else if category == "all" {
            "model"
        } else {
            "model_category"
        };
        push_count_row(
            &mut rows,
            scope,
            &model_id,
            &category,
            "record_count",
            selected.len(),
        );
        push_bool_rate(
            &mut rows,
            scope,
            &model_id,
            &category,
            "routing_accuracy",
            selected.iter().filter_map(|score| score.routing_correct),
        );
        push_bool_rate(
            &mut rows,
            scope,
            &model_id,
            &category,
            "dataset_selection_accuracy",
            selected.iter().filter_map(|score| score.dataset_correct),
        );
        push_bool_rate(
            &mut rows,
            scope,
            &model_id,
            &category,
            "query_plan_validity_rate",
            selected.iter().filter_map(|score| score.query_plan_valid),
        );
        push_bool_rate(
            &mut rows,
            scope,
            &model_id,
            &category,
            "json_schema_success_rate",
            selected.iter().filter_map(|score| score.schema_success),
        );
        let covered = selected
            .iter()
            .filter_map(|score| score.required_facts_covered)
            .sum::<usize>();
        let required = selected
            .iter()
            .filter_map(|score| score.required_facts_total)
            .sum::<usize>();
        if required > 0 {
            rows.push(metric_row(
                scope,
                &model_id,
                &category,
                "required_fact_lexical_coverage",
                ratio(covered, required),
                covered,
                required,
            ));
        }
        let forbidden = selected
            .iter()
            .filter_map(|score| score.forbidden_claim_matches)
            .sum::<usize>();
        let forbidden_cases = selected
            .iter()
            .filter(|score| score.forbidden_claim_matches.is_some())
            .count();
        if forbidden_cases > 0 {
            rows.push(SummaryRow {
                scope: scope.to_string(),
                model_id: model_id.clone(),
                category: category.clone(),
                metric: "forbidden_claim_lexical_match_count".to_string(),
                value: forbidden.to_string(),
                numerator: forbidden.to_string(),
                denominator: forbidden_cases.to_string(),
            });
        }
        push_bool_rate(
            &mut rows,
            scope,
            &model_id,
            &category,
            "failure_rate",
            selected.iter().map(|score| score.failure),
        );
        push_bool_rate(
            &mut rows,
            scope,
            &model_id,
            &category,
            "truncation_rate",
            selected.iter().filter_map(|score| score.truncated),
        );

        let generation = selected
            .iter()
            .filter_map(|score| records[score.record_index].generation_duration_ms)
            .map(|value| value as f64)
            .collect::<Vec<_>>();
        push_statistic(
            &mut rows,
            scope,
            &model_id,
            &category,
            "median_generation_latency_ms",
            median(&generation),
            generation.len(),
        );
        push_statistic(
            &mut rows,
            scope,
            &model_id,
            &category,
            "p95_generation_latency_ms",
            percentile_nearest_rank(&generation, 0.95),
            generation.len(),
        );
        let throughput = selected
            .iter()
            .filter_map(|score| records[score.record_index].tokens_per_second)
            .collect::<Vec<_>>();
        push_statistic(
            &mut rows,
            scope,
            &model_id,
            &category,
            "median_tokens_per_second",
            median(&throughput),
            throughput.len(),
        );
        let cold_loads = selected
            .iter()
            .filter_map(|score| {
                let record = &records[score.record_index];
                record
                    .cold_start
                    .filter(|cold| *cold)
                    .and(record.load_duration_ms)
            })
            .map(|value| value as f64)
            .collect::<Vec<_>>();
        push_statistic(
            &mut rows,
            scope,
            &model_id,
            &category,
            "cold_model_load_time_ms",
            median(&cold_loads),
            cold_loads.len(),
        );
        let memory = selected
            .iter()
            .filter_map(|score| records[score.record_index].process_memory_bytes)
            .max();
        if let Some(memory) = memory {
            rows.push(SummaryRow {
                scope: scope.to_string(),
                model_id: model_id.clone(),
                category: category.clone(),
                metric: "peak_observed_process_memory_bytes".to_string(),
                value: memory.to_string(),
                numerator: memory.to_string(),
                denominator: selected.len().to_string(),
            });
        }
    }

    render_summary(&rows)
}

/**
 * Appends a human-readable summary of the given ratings to the summary CSV in the specified run directory.
 *
 * # Arguments
 * * `run_directory` - The directory containing the summary CSV.
 * * `ratings` - The list of human rating rows.
 * * `map` - A mapping from blind IDs to their corresponding blind map entries.
 */
fn append_human_summary(
    run_directory: &Path,
    ratings: &[RatingRow],
    map: &BTreeMap<&str, &BlindMapEntry>,
) -> Result<(), String> {
    let summary_path = run_directory.join(SUMMARY_FILE_NAME);
    let existing = fs::read_to_string(&summary_path)
        .map_err(|error| format!("failed to read '{}': {error}", summary_path.display()))?;
    let mut rows = Vec::new();
    let mut groups = BTreeSet::new();
    for rating in ratings {
        let entry = map[rating.blind_id.as_str()];
        groups.insert((entry.model_id.clone(), entry.category.clone()));
        groups.insert((entry.model_id.clone(), "all".to_string()));
    }
    groups.insert(("all".to_string(), "all".to_string()));
    for (model_id, category) in groups {
        let selected = ratings
            .iter()
            .filter(|rating| {
                let entry = map[rating.blind_id.as_str()];
                (model_id == "all" || entry.model_id == model_id)
                    && (category == "all" || entry.category == category)
            })
            .collect::<Vec<_>>();
        let scores = selected
            .iter()
            .map(|rating| {
                rating
                    .rater_1_score
                    .expect("primary ratings were validated") as f64
            })
            .collect::<Vec<_>>();
        let scope = if model_id == "all" {
            "overall"
        } else if category == "all" {
            "model"
        } else {
            "model_category"
        };
        push_statistic(
            &mut rows,
            scope,
            &model_id,
            &category,
            "mean_human_score_rater_1",
            mean(&scores),
            scores.len(),
        );
    }
    let paired = ratings
        .iter()
        .filter_map(|rating| rating.rater_1_score.zip(rating.rater_2_score))
        .collect::<Vec<_>>();
    if !paired.is_empty() {
        rows.push(SummaryRow {
            scope: "inter_rater".to_string(),
            model_id: "all".to_string(),
            category: "all".to_string(),
            metric: "rater_2_coverage".to_string(),
            value: format_float(ratio(paired.len(), ratings.len())),
            numerator: paired.len().to_string(),
            denominator: ratings.len().to_string(),
        });
        if let Some(kappa) = quadratic_weighted_kappa(&paired) {
            rows.push(SummaryRow {
                scope: "inter_rater".to_string(),
                model_id: "all".to_string(),
                category: "all".to_string(),
                metric: "quadratic_weighted_cohens_kappa".to_string(),
                value: format_float(kappa),
                numerator: paired.len().to_string(),
                denominator: ratings.len().to_string(),
            });
        }
    }
    let mut combined = existing;
    if !combined.ends_with('\n') {
        combined.push('\n');
    }
    let rendered = render_summary(&rows);
    // skip the first line (header)
    combined.push_str(
        rendered
            .lines()
            .skip(1)
            .collect::<Vec<_>>()
            .join("\n")
            .as_str(),
    );
    combined.push('\n');

    replace_file(&summary_path, combined.as_bytes())
}

/** Returns the given human ratings as a CSV string. */
fn human_scores_csv(ratings: &[RatingRow], map: &BTreeMap<&str, &BlindMapEntry>) -> String {
    let mut csv = String::new();
    push_csv_row(
        &mut csv,
        &[
            "blind_id",
            "model_id",
            "case_id",
            "category",
            "difficulty",
            "attempt",
            "rater_1_score",
            "rater_1_notes",
            "rater_2_score",
            "rater_2_notes",
        ],
    );
    for rating in ratings {
        let entry = map[rating.blind_id.as_str()];
        push_csv_row_owned(
            &mut csv,
            vec![
                rating.blind_id.clone(),
                entry.model_id.clone(),
                entry.case_id.clone(),
                entry.category.clone(),
                entry.difficulty.clone(),
                entry.attempt.to_string(),
                rating
                    .rater_1_score
                    .map(|score| score.to_string())
                    .unwrap_or_default(),
                rating.rater_1_notes.clone(),
                rating
                    .rater_2_score
                    .map(|score| score.to_string())
                    .unwrap_or_default(),
                rating.rater_2_notes.clone(),
            ],
        );
    }

    csv
}

/** Parses human ratings from the given CSV file path. */
fn parse_ratings(path: &Path) -> Result<Vec<RatingRow>, String> {
    let content = fs::read_to_string(path)
        .map_err(|error| format!("failed to read ratings '{}': {error}", path.display()))?;
    let rows = parse_csv(&content)?;
    let Some(header) = rows.first() else {
        return Ok(Vec::new());
    };
    let expected = [
        "blind_id",
        "rater_1_score",
        "rater_1_notes",
        "rater_2_score",
        "rater_2_notes",
    ];
    if header.iter().map(String::as_str).collect::<Vec<_>>() != expected {
        return Err(format!(
            "unexpected human-ratings.csv header; expected {}",
            expected.join(",")
        ));
    }
    rows.into_iter()
        .skip(1)
        .filter(|row| row.iter().any(|field| !field.trim().is_empty()))
        .enumerate()
        .map(|(index, row)| {
            if row.len() != expected.len() {
                return Err(format!(
                    "rating row {} has {} columns instead of {}",
                    index + 2,
                    row.len(),
                    expected.len()
                ));
            }
            Ok(RatingRow {
                blind_id: row[0].trim().to_string(),
                rater_1_score: parse_score(&row[1], index + 2, "rater_1_score")?,
                rater_1_notes: row[2].clone(),
                rater_2_score: parse_score(&row[3], index + 2, "rater_2_score")?,
                rater_2_notes: row[4].clone(),
            })
        })
        .collect()
}

/** Parses a score from the given CSV field. */
fn parse_score(value: &str, row: usize, column: &str) -> Result<Option<u8>, String> {
    if value.trim().is_empty() {
        return Ok(None);
    }

    value
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|score| (1..=3).contains(score))
        .map(Some)
        .ok_or_else(|| format!("row {row} {column} must be blank or an integer from 1 to 3"))
}

/**
 * Parses the given CSV content into a vector of rows, where each row is a vector of strings.
 * Handles quoted fields and escaped quotes.
 *
 * # Returns
 * The parsed rows as a vector of vectors of strings, or an error message if the CSV is malformed.
 */
fn parse_csv(content: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = content.chars().peekable();
    let mut quoted = false;
    while let Some(character) = chars.next() {
        // process each character in the CSV content:
        // if the character is a quote and the next character is also a quote, treat it as an escaped quote
        // if the character is a quote but the next character is not a quote, toggle the quoted state
        // if the character is a comma and we are not inside quotes, treat it as a field separator
        // if the character is a newline and we are not inside quotes, treat it as a row separator
        match character {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\n' if !quoted => {
                if field.ends_with('\r') {
                    field.pop();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            character => field.push(character),
        }
    }

    if quoted {
        return Err("human-ratings.csv contains an unterminated quoted field".to_string());
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }

    Ok(rows)
}

/**
 * Checks if the output lexically matches the expectation.
 *
 * # Returns
 * `true` if all significant tokens in the expectation are present in the output, `false` otherwise.
 */
fn lexical_match(output: &str, expectation: &str) -> bool {
    let output = significant_tokens(output)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let expected = significant_tokens(expectation);
    !expected.is_empty() && expected.into_iter().all(|token| output.contains(&token))
}

/**
 * Extracts and returns the significant tokens from the given string.
 * Significant tokens are alphanumeric words that are not in the list of stop words.
 *
 * # Returns
 * A vector of significant tokens as strings.
 */
fn significant_tokens(value: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "a", "an", "and", "at", "be", "both", "by", "for", "from", "in", "into", "is", "keep",
        "of", "on", "or", "the", "to", "use", "was", "with",
    ];
    value
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty() && !STOP_WORDS.contains(token))
        .map(str::to_string)
        .collect()
}

fn is_human_scored_category(category: &str) -> bool {
    matches!(
        category,
        GROUNDED_CHAT | "session_analysis_coaching" | "training_plan_personalization"
    )
}

/**
 * Pushes a boolean rate row into the summary.
 *
 * # Parameters
 * - `rows`: The vector of summary rows to push into.
 * - `scope`: The scope of the metric.
 * - `model_id`: The model ID.
 * - `category`: The category of the metric.
 * - `metric`: The name of the metric.
 * - `values`: An iterator over boolean values representing the metric.
 */
fn push_bool_rate(
    rows: &mut Vec<SummaryRow>,
    scope: &str,
    model_id: &str,
    category: &str,
    metric: &str,
    values: impl Iterator<Item = bool>,
) {
    let values = values.collect::<Vec<_>>();
    if values.is_empty() {
        return;
    }

    let correct = values.iter().filter(|value| **value).count();
    rows.push(metric_row(
        scope,
        model_id,
        category,
        metric,
        ratio(correct, values.len()),
        correct,
        values.len(),
    ));
}

fn metric_row(
    scope: &str,
    model_id: &str,
    category: &str,
    metric: &str,
    value: f64,
    numerator: usize,
    denominator: usize,
) -> SummaryRow {
    SummaryRow {
        scope: scope.to_string(),
        model_id: model_id.to_string(),
        category: category.to_string(),
        metric: metric.to_string(),
        value: format_float(value),
        numerator: numerator.to_string(),
        denominator: denominator.to_string(),
    }
}

/**
 * Pushes a count row into the summary.
 *
 * # Parameters
 * - `rows`: The vector of summary rows to push into.
 * - `scope`: The scope of the metric.
 * - `model_id`: The model ID.
 * - `category`: The category of the metric.
 * - `metric`: The name of the metric.
 * - `count`: The count value to push.
 */
fn push_count_row(
    rows: &mut Vec<SummaryRow>,
    scope: &str,
    model_id: &str,
    category: &str,
    metric: &str,
    count: usize,
) {
    rows.push(SummaryRow {
        scope: scope.to_string(),
        model_id: model_id.to_string(),
        category: category.to_string(),
        metric: metric.to_string(),
        value: count.to_string(),
        numerator: count.to_string(),
        denominator: count.to_string(),
    });
}

/**
 * Pushes a statistical row into the summary.
 *
 * # Parameters
 * - `rows`: The vector of summary rows to push into.
 * - `scope`: The scope of the metric.
 * - `model_id`: The model ID.
 * - `category`: The category of the metric.
 * - `metric`: The name of the metric.
 * - `value`: The statistical value to push.
 * - `sample_count`: The number of samples used to compute the statistic.
 */
fn push_statistic(
    rows: &mut Vec<SummaryRow>,
    scope: &str,
    model_id: &str,
    category: &str,
    metric: &str,
    value: Option<f64>,
    sample_count: usize,
) {
    if let Some(value) = value {
        rows.push(SummaryRow {
            scope: scope.to_string(),
            model_id: model_id.to_string(),
            category: category.to_string(),
            metric: metric.to_string(),
            value: format_float(value),
            numerator: String::new(),
            denominator: sample_count.to_string(),
        });
    }
}

/**
 * Renders the summary rows as a CSV string.
 *
 * # Parameters
 * - `rows`: The slice of summary rows to render.
 *
 * # Returns
 * A CSV-formatted string representing the summary rows.
 */
fn render_summary(rows: &[SummaryRow]) -> String {
    let mut csv = String::new();
    push_csv_row(
        &mut csv,
        &[
            "scope",
            "model_id",
            "category",
            "metric",
            "value",
            "numerator",
            "denominator",
        ],
    );
    for row in rows {
        push_csv_row_owned(
            &mut csv,
            vec![
                row.scope.clone(),
                row.model_id.clone(),
                row.category.clone(),
                row.metric.clone(),
                row.value.clone(),
                row.numerator.clone(),
                row.denominator.clone(),
            ],
        );
    }

    csv
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }

    let mut values = values.to_vec();
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let middle = values.len() / 2;
    if values.len() % 2 == 0 {
        Some((values[middle - 1] + values[middle]) / 2.0)
    } else {
        Some(values[middle])
    }
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/** Returns the nearest-rank percentile of the given values. */
fn percentile_nearest_rank(values: &[f64], percentile: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }

    let mut values = values.to_vec();
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let rank = (percentile * values.len() as f64).ceil() as usize;
    Some(values[rank.saturating_sub(1).min(values.len() - 1)])
}

/**
 * Returns the quadratic weighted kappa for the given pairs of ratings.
 * This measures the agreement between two sets of ratings, taking into account the possibility of
 * agreement occurring by chance.
 *
 * # Returns
 * An `Option<f64>` between 0.0 and 1.0 representing the level of agreement, or `None` if the input is empty.
 */
fn quadratic_weighted_kappa(pairs: &[(u8, u8)]) -> Option<f64> {
    if pairs.is_empty() {
        return None;
    }

    let mut first = [0_usize; 3];
    let mut second = [0_usize; 3];
    let mut observed = 0.0;
    for &(left, right) in pairs {
        first[(left - 1) as usize] += 1;
        second[(right - 1) as usize] += 1;
        observed += ((left as f64 - right as f64) / 2.0).powi(2);
    }
    observed /= pairs.len() as f64;
    let mut expected = 0.0;
    for (left, left_count) in first.iter().enumerate() {
        for (right, right_count) in second.iter().enumerate() {
            let probability =
                (*left_count as f64 * *right_count as f64) / (pairs.len() * pairs.len()) as f64;
            expected += probability * ((left as f64 - right as f64) / 2.0).powi(2);
        }
    }

    if expected == 0.0 {
        return (observed == 0.0).then_some(1.0);
    }
    Some(1.0 - observed / expected)
}

/**
 * Returns the ratio of the numerator to the denominator.
 * If the denominator is zero, returns `0.0`.
 */
fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f64 / denominator as f64
    }
}

/** Formats the given floating-point value as a string with six decimal places. */
fn format_float(value: f64) -> String {
    format!("{value:.6}")
}

fn optional_bool(value: Option<bool>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn optional_usize(value: Option<usize>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn push_csv_row(output: &mut String, fields: &[&str]) {
    push_csv_row_owned(
        output,
        fields.iter().map(|field| (*field).to_string()).collect(),
    );
}

/** Pushes a new row to the given CSV output string. */
fn push_csv_row_owned(output: &mut String, fields: Vec<String>) {
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push('"');
        output.push_str(&field.replace('"', "\"\""));
        output.push('"');
    }
    output.push('\n');
}

fn write_new_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let mut content = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("failed to serialize '{}': {error}", path.display()))?;
    content.push(b'\n');
    write_new_file(path, &content)
}

fn write_new_file(path: &Path, content: impl AsRef<[u8]>) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("failed to create '{}': {error}", path.display()))?;
    file.write_all(content.as_ref())
        .map_err(|error| format!("failed to write '{}': {error}", path.display()))?;
    file.sync_all()
        .map_err(|error| format!("failed to synchronize '{}': {error}", path.display()))
}

fn replace_file(path: &Path, content: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
        .map_err(|error| format!("failed to open '{}': {error}", path.display()))?;
    file.write_all(content)
        .map_err(|error| format!("failed to write '{}': {error}", path.display()))?;
    file.sync_all()
        .map_err(|error| format!("failed to synchronize '{}': {error}", path.display()))
}

/**
 * Updates the run manifest to reflect that human ratings have been finalized.
 * This includes updating the derived artifacts status and recalculating checksums for relevant files.
 */
fn update_manifest_after_ratings(run_directory: &Path) -> Result<(), String> {
    let path = run_directory.join("manifest.json");
    let mut manifest: Value = serde_json::from_slice(
        &fs::read(&path)
            .map_err(|error| format!("failed to read '{}': {error}", path.display()))?,
    )
    .map_err(|error| format!("invalid run manifest '{}': {error}", path.display()))?;
    let artifacts = manifest
        .get_mut("artifacts")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "run manifest has no artifacts object".to_string())?;
    artifacts.insert(
        "derived_artifacts_status".to_string(),
        Value::String("human_ratings_finalized".to_string()),
    );
    let checksums = artifacts
        .entry("derived_artifacts_sha256")
        .or_insert_with(|| Value::Object(Default::default()))
        .as_object_mut()
        .ok_or_else(|| "manifest derived_artifacts_sha256 is not an object".to_string())?;
    for file_name in [
        HUMAN_RATINGS_FILE_NAME,
        HUMAN_SCORES_FILE_NAME,
        SUMMARY_FILE_NAME,
    ] {
        let bytes = fs::read(run_directory.join(file_name)).map_err(|error| {
            format!(
                "failed to checksum '{}': {error}",
                run_directory.join(file_name).display()
            )
        })?;
        checksums.insert(file_name.to_string(), Value::String(sha256_bytes(&bytes)));
    }
    let mut content = serde_json::to_vec_pretty(&manifest)
        .map_err(|error| format!("failed to serialize '{}': {error}", path.display()))?;
    content.push(b'\n');
    replace_file(&path, &content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lexical_matching_is_case_and_punctuation_insensitive() {
        assert!(lexical_match(
            "Pace consistency had a score of 88.",
            "Pace consistency score 88"
        ));
        assert!(!lexical_match(
            "There were three sessions.",
            "Four sessions"
        ));
    }

    #[test]
    fn csv_parser_round_trips_quotes_commas_and_newlines() {
        let mut csv = String::new();
        push_csv_row_owned(
            &mut csv,
            vec!["a,b".to_string(), "a \"quote\"\nand line".to_string()],
        );
        assert_eq!(
            parse_csv(&csv).unwrap(),
            vec![vec!["a,b".to_string(), "a \"quote\"\nand line".to_string()]]
        );
    }

    #[test]
    fn weighted_kappa_handles_agreement_and_disagreement() {
        assert_eq!(
            quadratic_weighted_kappa(&[(1, 1), (2, 2), (3, 3)]),
            Some(1.0)
        );
        assert!(quadratic_weighted_kappa(&[(1, 3), (3, 1)]).unwrap() < 0.0);
    }

    #[test]
    fn scoring_generates_blinded_artifacts_and_only_unblinds_complete_ratings() {
        let directory = tempfile::tempdir().unwrap();
        let records = [
            json!({
                "case_id": "routing-001", "category": "tool_routing",
                "difficulty": "straightforward", "fixture_id": "fixture-1",
                "expected": {"required_facts": [], "forbidden_claims": [], "expected_action": "respond", "expected_dataset": null},
                "model_id": "model-a", "model_revision": "r1", "model_sha256": "aaa", "attempt": 1,
                "status": "completed", "output": "{\"action\":\"respond\"}", "parsed_output": {"action": "respond"},
                "generation_duration_ms": 100, "load_duration_ms": 50, "completion_tokens": 8, "maximum_output_tokens": 512,
                "tokens_per_second": 80.0, "cold_start": true, "process_memory_bytes": 1000
            }),
            json!({
                "case_id": "query-001", "category": "query_planning_retrieval",
                "difficulty": "straightforward", "fixture_id": "fixture-1",
                "expected": {"required_facts": [], "forbidden_claims": [], "expected_action": "query_user_data", "expected_dataset": "sessions"},
                "model_id": "model-a", "model_revision": "r1", "model_sha256": "aaa", "attempt": 1,
                "status": "completed", "output": "query", "parsed_output": {"mode": "rows", "fields": ["session_id"], "limit": 1},
                "generation_duration_ms": 200, "load_duration_ms": 0, "completion_tokens": 10, "maximum_output_tokens": 768,
                "tokens_per_second": 50.0, "cold_start": false, "process_memory_bytes": 1200
            }),
            json!({
                "case_id": "grounded-001", "category": "grounded_chat",
                "difficulty": "straightforward", "fixture_id": "fixture-1",
                "expected": {"required_facts": ["Three sessions"], "forbidden_claims": ["Four sessions"], "expected_action": null, "expected_dataset": null},
                "model_id": "model-a", "model_revision": "r1", "model_sha256": "aaa", "attempt": 1,
                "status": "completed", "output": "There are three sessions.", "parsed_output": "There are three sessions.",
                "generation_duration_ms": 300, "load_duration_ms": 0, "completion_tokens": 12, "maximum_output_tokens": 1024,
                "tokens_per_second": 40.0, "cold_start": false, "process_memory_bytes": 1100
            }),
        ];
        let raw = records
            .iter()
            .map(|record| serde_json::to_string(record).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(
            directory.path().join("raw-results.jsonl"),
            format!("{raw}\n"),
        )
        .unwrap();
        fs::write(
            directory.path().join("manifest.json"),
            "{\"artifacts\":{\"derived_artifacts_sha256\":{}}}\n",
        )
        .unwrap();
        let case_set: EvaluationCaseSet = serde_json::from_value(json!({
            "schema_version": 1, "case_set_id": "test", "fixture_set_id": "test-fixtures",
            "status": "test", "created_at": "2026-11-18",
            "cases": [
                {"id": "routing-001", "version": 1, "category": "tool_routing", "difficulty": "straightforward", "fixture_id": "fixture-1", "input": {"question": "route"}, "expected": {"required_facts": [], "forbidden_claims": [], "expected_action": "respond", "expected_dataset": null}},
                {"id": "query-001", "version": 1, "category": "query_planning_retrieval", "difficulty": "straightforward", "fixture_id": "fixture-1", "input": {"question": "query"}, "expected": {"required_facts": [], "forbidden_claims": [], "expected_action": "query_user_data", "expected_dataset": "sessions"}},
                {"id": "grounded-001", "version": 1, "category": "grounded_chat", "difficulty": "straightforward", "fixture_id": "fixture-1", "input": {"question": "How many?"}, "expected": {"required_facts": ["Three sessions"], "forbidden_claims": ["Four sessions"], "expected_action": null, "expected_dataset": null}}
            ]
        }))
        .unwrap();
        let fixture_set: EvaluationFixtureSet = serde_json::from_value(json!({
            "schema_version": 1, "fixture_set_id": "test-fixtures", "status": "test",
            "created_at": "2026-11-18",
            "fixtures": [{"id": "fixture-1", "kind": "test", "data": {"sessions": 3}}]
        }))
        .unwrap();

        let files = generate_scoring_artifacts(directory.path(), &case_set, &fixture_set).unwrap();
        assert_eq!(files.len(), 5);
        let automatic =
            fs::read_to_string(directory.path().join(AUTOMATIC_SCORES_FILE_NAME)).unwrap();
        assert!(automatic.contains("\"routing_correct\""));
        assert!(automatic.contains("\"query_plan_valid\""));
        let blinded = fs::read_to_string(directory.path().join(BLINDED_OUTPUTS_FILE_NAME)).unwrap();
        assert!(blinded.contains("There are three sessions."));
        assert!(!blinded.contains("model-a"));

        assert!(finalize_human_ratings(directory.path()).is_err());
        let ratings_path = directory.path().join(HUMAN_RATINGS_FILE_NAME);
        let ratings = fs::read_to_string(&ratings_path).unwrap().replace(
            "\"B001\",\"\",\"\",\"\",\"\"",
            "\"B001\",\"3\",\"\",\"\",\"\"",
        );
        fs::write(&ratings_path, ratings).unwrap();
        finalize_human_ratings(directory.path()).unwrap();
        let human = fs::read_to_string(directory.path().join(HUMAN_SCORES_FILE_NAME)).unwrap();
        assert!(human.contains("model-a"));
    }
}
