use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use serde_json::{Map, Value};

use super::artifacts::{
    sha256_bytes, CHARTS_DIRECTORY_PATH, MANIFEST_FILE_NAME, REPORT_FILE_NAME, STATISTICS_FILE_NAME,
};
use super::scoring::{AUTOMATIC_SCORES_FILE_NAME, HUMAN_SCORES_FILE_NAME};

const QUALITY_SPEED_CHART: &str = "charts/quality-vs-speed.svg";
const QUALITY_SIZE_CHART: &str = "charts/quality-vs-model-size.svg";
const CATEGORY_CHART: &str = "charts/human-score-by-category.svg";
const BOOTSTRAP_ITERATIONS: usize = 10000;
/** The statistical threshold used to decide whether differences are statistically significant or not. */
const SIGNIFICANCE_LEVEL: f64 = 0.05;

/** Human evaluation categories. */
const HUMAN_CATEGORIES: [&str; 3] = [
    "grounded_chat",
    "session_analysis_coaching",
    "training_plan_personalization",
];

const MODEL_COLORS: [&str; 3] = ["#2563eb", "#16a34a", "#dc2626"];

#[derive(Clone, Debug)]
struct ModelInfo {
    id: String,
    display_name: String,
    parameter_billions: f64,
}

#[derive(Clone, Debug)]
struct AutomaticRow {
    model_id: String,
    category: String,
    schema_success: Option<bool>,
    routing_correct: Option<bool>,
    dataset_correct: Option<bool>,
    query_plan_valid: Option<bool>,
    required_facts_covered: Option<usize>,
    required_facts_total: Option<usize>,
    forbidden_claim_matches: Option<usize>,
    failure: bool,
    truncated: Option<bool>,
    generation_duration_ms: Option<f64>,
    tokens_per_second: Option<f64>,
    cold_load_duration_ms: Option<f64>,
    process_memory_bytes: Option<u64>,
}

#[derive(Clone, Debug)]
struct HumanRow {
    model_id: String,
    case_id: String,
    category: String,
    attempt: u32,
    rater_1_score: u8,
}

#[derive(Default)]
struct AutomaticAggregate {
    count: usize,
    schema: Vec<bool>,
    routing: Vec<bool>,
    dataset: Vec<bool>,
    query: Vec<bool>,
    required_covered: usize,
    required_total: usize,
    forbidden_matches: usize,
    failures: usize,
    truncations: Vec<bool>,
    generation_ms: Vec<f64>,
    tokens_per_second: Vec<f64>,
    cold_load_ms: Vec<f64>,
    peak_memory_bytes: Option<u64>,
}

#[derive(Clone, Debug)]
struct HumanAggregate {
    count: usize,
    score_counts: [usize; 3],
    mean: f64,
    median: f64,
}

#[derive(Debug, Serialize)]
struct StatisticalAnalysis {
    schema_version: u32,
    generated_at_utc: String,
    primary_score: &'static str,
    significance_level: f64,
    confidence_level: f64,
    bootstrap_iterations: usize,
    friedman: FriedmanResult,
    pairwise_policy: &'static str,
    pairwise_wilcoxon: Vec<WilcoxonResult>,
}

/**
 * Stores the omnibus comparison across all models. The Friedman test ranks each
 * case's paired model scores, tests whether their rank distributions differ and
 * reports Kendall's W with a bootstrap confidence interval as the effect size.
 * Kendall's W answers the question of how consistently do the cases distinguish
 * the models, in a 0..1 range where 0 indicates no consistency and 1 means every
 * case ranks the models in the same order.
 */
#[derive(Clone, Debug, Serialize)]
struct FriedmanResult {
    model_order: Vec<String>,
    paired_case_count: usize,
    statistic: f64,
    degrees_of_freedom: usize,
    p_value: f64,
    kendalls_w: f64,
    kendalls_w_ci_95: [f64; 2],
    significant: bool,
}

/**
 * Stores one post-hoc comparison between two models. The Wilcoxon signed-rank
 * test ranks their non-zero paired score differences, applies Holm correction
 * across comparisons and reports rank-biserial effect and bootstrap intervals.
 * Holm correction prevents false positives due to multiple comparisons, while
 * rank-biserial correlation shows the direction and size of the difference
 * between the models in a -1..1 range, where negative values indicate model B
 * is better and positive values indicate model A is better, and near 0 scores
 * indicate negligible differences between the models.
 */
#[derive(Clone, Debug, Serialize)]
struct WilcoxonResult {
    model_a: String,
    model_b: String,
    paired_case_count: usize,
    non_zero_difference_count: usize,
    median_difference_a_minus_b: f64,
    median_difference_ci_95: [f64; 2],
    positive_rank_sum: f64,
    negative_rank_sum: f64,
    raw_p_value: f64,
    holm_adjusted_p_value: f64,
    rank_biserial_correlation: f64,
    rank_biserial_ci_95: [f64; 2],
    significant_after_holm: bool,
}

/** A simple deterministic random number generator based on bitwise operations. */
struct DeterministicRng(u64);

impl DeterministicRng {
    /** Creates a new `DeterministicRng` with the given seed. If the seed is 0, a fixed non-zero value is used. */
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9e3779b97f4a7c15 } else { seed })
    }

    /** Returns a pseudo-random index in the range 0..length. */
    fn index(&mut self, length: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 as usize) % length
    }
}

/** Represents a point in a scatter chart with x and y coordinates, a label and a color. */
struct ChartPoint {
    x: f64,
    y: f64,
    label: String,
    color: String,
}

struct CsvTable {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl CsvTable {
    /** Returns the index of the column with the given name, or an error if it does not exist. */
    fn column(&self, name: &str) -> Result<usize, String> {
        self.header
            .iter()
            .position(|column| column == name)
            .ok_or_else(|| format!("CSV is missing required column '{name}'"))
    }
}

/** Generates the reproducible report, statistics and SVG charts. */
pub(super) fn generate_report(run_directory: &Path) -> Result<(), String> {
    let manifest_path = run_directory.join(MANIFEST_FILE_NAME);
    let mut manifest: Value = serde_json::from_slice(
        &fs::read(&manifest_path)
            .map_err(|error| format!("failed to read '{}': {error}", manifest_path.display()))?,
    )
    .map_err(|error| {
        format!(
            "invalid run manifest '{}': {error}",
            manifest_path.display()
        )
    })?;
    let artifact_status = manifest
        .pointer("/artifacts/derived_artifacts_status")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    if artifact_status != "human_ratings_finalized" {
        return Err(format!(
            "human ratings must be finalized before report generation; manifest status is '{artifact_status}'"
        ));
    }

    let models = manifest_models(&manifest)?;
    if models.len() != 3 {
        return Err(format!(
            "the thesis report requires exactly three models, but the manifest contains {}",
            models.len()
        ));
    }

    let automatic = read_automatic_rows(&run_directory.join(AUTOMATIC_SCORES_FILE_NAME))?;
    let human = read_human_rows(&run_directory.join(HUMAN_SCORES_FILE_NAME))?;
    validate_report_inputs(&models, &automatic, &human)?;

    let paired = paired_primary_scores(&models, &human)?;
    let statistics = statistical_analysis(&models, &paired, manifest_run_id(&manifest))?;
    let report = render_report(&manifest, &models, &automatic, &human, &statistics);
    let quality_speed = quality_speed_chart(&models, &automatic, &human);
    let quality_size = quality_size_chart(&models, &human);
    let category = category_chart(&models, &human);
    let mut statistics_json = serde_json::to_vec_pretty(&statistics)
        .map_err(|error| format!("failed to serialize statistical analysis: {error}"))?;
    statistics_json.push(b'\n');

    let outputs = [
        (REPORT_FILE_NAME, report.into_bytes()),
        (STATISTICS_FILE_NAME, statistics_json),
        (QUALITY_SPEED_CHART, quality_speed.into_bytes()),
        (QUALITY_SIZE_CHART, quality_size.into_bytes()),
        (CATEGORY_CHART, category.into_bytes()),
    ];
    for (relative_path, _) in &outputs {
        let path = run_directory.join(relative_path);
        if path.exists() {
            return Err(format!(
                "report artifact '{}' already exists; run bundles are not overwritten",
                path.display()
            ));
        }
    }

    fs::create_dir_all(run_directory.join(CHARTS_DIRECTORY_PATH)).map_err(|error| {
        format!(
            "failed to create charts directory in '{}': {error}",
            run_directory.display()
        )
    })?;
    for (relative_path, content) in &outputs {
        write_new_file(&run_directory.join(relative_path), content)?;
    }
    update_manifest_after_report(run_directory, &mut manifest, &outputs)?;

    Ok(())
}

/** Returns the list of models described in the given run manifest. */
fn manifest_models(manifest: &Value) -> Result<Vec<ModelInfo>, String> {
    manifest
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| "run manifest has no models array".to_string())?
        .iter()
        .map(|model| {
            let id = required_json_string(model, "id", "model")?;
            let display_name = required_json_string(model, "display_name", "model")?;
            let parameter_count = required_json_string(model, "parameter_count", "model")?;
            let parameter_billions = parameter_count
                .trim_end_matches(|character: char| character.is_ascii_alphabetic())
                .parse::<f64>()
                .map_err(|_| format!("invalid model parameter count '{parameter_count}'"))?;
            Ok(ModelInfo {
                id,
                display_name,
                parameter_billions,
            })
        })
        .collect()
}

/**
 * Returns the value of the specified key from the given JSON object as a string,
 * or an error if the key is missing or not a string.
 */
fn required_json_string(value: &Value, key: &str, context: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("{context} is missing string field '{key}'"))
}

/** Returns the run ID from the given run manifest. */
fn manifest_run_id(manifest: &Value) -> &str {
    manifest
        .get("run_id")
        .and_then(Value::as_str)
        .unwrap_or("unknown-run")
}

/** Returns the automatic evaluation rows from the given CSV file. */
fn read_automatic_rows(path: &Path) -> Result<Vec<AutomaticRow>, String> {
    let table = read_csv(path)?;
    let model = table.column("model_id")?;
    let category = table.column("category")?;
    let schema = table.column("schema_success")?;
    let routing = table.column("routing_correct")?;
    let dataset = table.column("dataset_correct")?;
    let query = table.column("query_plan_valid")?;
    let required_covered = table.column("required_facts_covered")?;
    let required_total = table.column("required_facts_total")?;
    let forbidden = table.column("forbidden_claim_matches")?;
    let failure = table.column("failure")?;
    let truncated = table.column("truncated")?;
    let generation = table.column("generation_duration_ms")?;
    let throughput = table.column("tokens_per_second")?;
    let cold_load = table.column("cold_load_duration_ms")?;
    let memory = table.column("process_memory_bytes")?;

    table
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let line = index + 2;
            Ok(AutomaticRow {
                model_id: required_field(row, model, line, "model_id")?.to_string(),
                category: required_field(row, category, line, "category")?.to_string(),
                schema_success: parse_optional_bool(
                    field(row, schema, line)?,
                    line,
                    "schema_success",
                )?,
                routing_correct: parse_optional_bool(
                    field(row, routing, line)?,
                    line,
                    "routing_correct",
                )?,
                dataset_correct: parse_optional_bool(
                    field(row, dataset, line)?,
                    line,
                    "dataset_correct",
                )?,
                query_plan_valid: parse_optional_bool(
                    field(row, query, line)?,
                    line,
                    "query_plan_valid",
                )?,
                required_facts_covered: parse_optional_number(
                    field(row, required_covered, line)?,
                    line,
                    "required_facts_covered",
                )?,
                required_facts_total: parse_optional_number(
                    field(row, required_total, line)?,
                    line,
                    "required_facts_total",
                )?,
                forbidden_claim_matches: parse_optional_number(
                    field(row, forbidden, line)?,
                    line,
                    "forbidden_claim_matches",
                )?,
                failure: parse_bool(
                    required_field(row, failure, line, "failure")?,
                    line,
                    "failure",
                )?,
                truncated: parse_optional_bool(field(row, truncated, line)?, line, "truncated")?,
                generation_duration_ms: parse_optional_float(
                    field(row, generation, line)?,
                    line,
                    "generation_duration_ms",
                )?,
                tokens_per_second: parse_optional_float(
                    field(row, throughput, line)?,
                    line,
                    "tokens_per_second",
                )?,
                cold_load_duration_ms: parse_optional_float(
                    field(row, cold_load, line)?,
                    line,
                    "cold_load_duration_ms",
                )?,
                process_memory_bytes: parse_optional_number(
                    field(row, memory, line)?,
                    line,
                    "process_memory_bytes",
                )?,
            })
        })
        .collect()
}

/** Returns the human evaluation rows from the given CSV file. */
fn read_human_rows(path: &Path) -> Result<Vec<HumanRow>, String> {
    let table = read_csv(path)?;
    let model = table.column("model_id")?;
    let case = table.column("case_id")?;
    let category = table.column("category")?;
    let attempt = table.column("attempt")?;
    let score = table.column("rater_1_score")?;

    table
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let line = index + 2;
            let rater_1_score = required_field(row, score, line, "rater_1_score")?
                .parse::<u8>()
                .ok()
                .filter(|score| (1..=3).contains(score))
                .ok_or_else(|| format!("line {line} rater_1_score must be 1, 2 or 3"))?;
            Ok(HumanRow {
                model_id: required_field(row, model, line, "model_id")?.to_string(),
                case_id: required_field(row, case, line, "case_id")?.to_string(),
                category: required_field(row, category, line, "category")?.to_string(),
                attempt: required_field(row, attempt, line, "attempt")?
                    .parse::<u32>()
                    .map_err(|_| format!("line {line} has invalid attempt"))?,
                rater_1_score,
            })
        })
        .collect()
}

/** Validates that the automatic and human evaluation rows cover all models in the manifest. */
fn validate_report_inputs(
    models: &[ModelInfo],
    automatic: &[AutomaticRow],
    human: &[HumanRow],
) -> Result<(), String> {
    if automatic.is_empty() {
        return Err("automatic-scores.csv contains no records".to_string());
    }
    if human.is_empty() {
        return Err("human-scores.csv contains no records".to_string());
    }

    let expected = models
        .iter()
        .map(|model| model.id.as_str())
        .collect::<BTreeSet<_>>();
    let automatic_models = automatic
        .iter()
        .map(|row| row.model_id.as_str())
        .collect::<BTreeSet<_>>();
    let human_models = human
        .iter()
        .map(|row| row.model_id.as_str())
        .collect::<BTreeSet<_>>();
    if automatic_models != expected || human_models != expected {
        return Err(
            "automatic and human score files must contain every manifest model".to_string(),
        );
    }

    Ok(())
}

/** Returns the aggregate statistics for the given automatic evaluation rows. */
fn aggregate_automatic<'a>(rows: impl Iterator<Item = &'a AutomaticRow>) -> AutomaticAggregate {
    let mut aggregate = AutomaticAggregate::default();
    for row in rows {
        aggregate.count += 1;
        if let Some(value) = row.schema_success {
            aggregate.schema.push(value);
        }
        if let Some(value) = row.routing_correct {
            aggregate.routing.push(value);
        }
        if let Some(value) = row.dataset_correct {
            aggregate.dataset.push(value);
        }
        if let Some(value) = row.query_plan_valid {
            aggregate.query.push(value);
        }
        aggregate.required_covered += row.required_facts_covered.unwrap_or(0);
        aggregate.required_total += row.required_facts_total.unwrap_or(0);
        aggregate.forbidden_matches += row.forbidden_claim_matches.unwrap_or(0);
        aggregate.failures += usize::from(row.failure);
        if let Some(value) = row.truncated {
            aggregate.truncations.push(value);
        }
        if let Some(value) = row.generation_duration_ms {
            aggregate.generation_ms.push(value);
        }
        if let Some(value) = row.tokens_per_second {
            aggregate.tokens_per_second.push(value);
        }
        if let Some(value) = row.cold_load_duration_ms {
            aggregate.cold_load_ms.push(value);
        }
        if let Some(value) = row.process_memory_bytes {
            aggregate.peak_memory_bytes = Some(
                aggregate
                    .peak_memory_bytes
                    .map_or(value, |current| current.max(value)),
            );
        }
    }

    aggregate
}

/** Returns the aggregate statistics for the given human evaluation rows. */
fn aggregate_human<'a>(rows: impl Iterator<Item = &'a HumanRow>) -> Option<HumanAggregate> {
    let scores = rows.map(|row| row.rater_1_score as f64).collect::<Vec<_>>();
    if scores.is_empty() {
        return None;
    }

    let mut counts = [0_usize; 3];
    for score in &scores {
        counts[*score as usize - 1] += 1;
    }

    Some(HumanAggregate {
        count: scores.len(),
        score_counts: counts,
        mean: mean(&scores).unwrap_or_default(),
        median: median(&scores).unwrap_or_default(),
    })
}

/**
 * Calculates the paired primary scores for the given models and human evaluation rows.
 *
 * # Returns
 * A 2D vector where each inner vector contains the primary scores for all models for a specific case and attempt.
 */
fn paired_primary_scores(
    models: &[ModelInfo],
    human: &[HumanRow],
) -> Result<Vec<Vec<f64>>, String> {
    let mut cases = BTreeMap::<(String, u32), BTreeMap<&str, u8>>::new();
    for row in human {
        let scores = cases.entry((row.case_id.clone(), row.attempt)).or_default();
        if scores
            .insert(row.model_id.as_str(), row.rater_1_score)
            .is_some()
        {
            return Err(format!(
                "duplicate human score for model {}, case {}, attempt {}",
                row.model_id, row.case_id, row.attempt
            ));
        }
    }

    let mut paired = Vec::with_capacity(cases.len());
    for ((case_id, attempt), scores) in cases {
        if scores.len() != models.len() {
            return Err(format!(
                "case {case_id}, attempt {attempt} has {} model scores instead of {}",
                scores.len(),
                models.len()
            ));
        }
        paired.push(
            models
                .iter()
                .map(|model| {
                    scores
                        .get(model.id.as_str())
                        .copied()
                        .map(|score| score as f64)
                        .ok_or_else(|| {
                            format!(
                                "case {case_id}, attempt {attempt} is missing model {}",
                                model.id
                            )
                        })
                })
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    if paired.is_empty() {
        return Err("no paired human scores are available".to_string());
    }

    Ok(paired)
}

/** Performs statistical analysis on the paired primary scores. */
fn statistical_analysis(
    models: &[ModelInfo],
    paired: &[Vec<f64>],
    run_id: &str,
) -> Result<StatisticalAnalysis, String> {
    let (statistic, kendalls_w) = friedman_metrics(paired)?;
    // chi-square survival function for df = 2
    let p_value = (-statistic / 2.0).exp();
    let seed = deterministic_seed(&format!("{run_id}:friedman"));
    let w_samples = bootstrap_friedman_w(paired, seed, BOOTSTRAP_ITERATIONS)?;
    let significant = p_value < SIGNIFICANCE_LEVEL;
    let friedman = FriedmanResult {
        model_order: models.iter().map(|model| model.id.clone()).collect(),
        paired_case_count: paired.len(),
        statistic,
        degrees_of_freedom: 2,
        p_value,
        kendalls_w,
        kendalls_w_ci_95: percentile_interval(&w_samples),
        significant,
    };

    let mut pairwise = Vec::new();
    if significant {
        for left in 0..models.len() {
            for right in (left + 1)..models.len() {
                let pairs = paired
                    .iter()
                    .map(|scores| (scores[left], scores[right]))
                    .collect::<Vec<_>>();
                pairwise.push(wilcoxon_result(
                    &models[left].id,
                    &models[right].id,
                    &pairs,
                    deterministic_seed(&format!(
                        "{run_id}:wilcoxon:{}:{}",
                        models[left].id, models[right].id
                    )),
                ));
            }
        }
        apply_holm_correction(&mut pairwise);
    }

    Ok(StatisticalAnalysis {
        schema_version: 1,
        generated_at_utc: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        primary_score: "rater_1_score",
        significance_level: SIGNIFICANCE_LEVEL,
        confidence_level: 0.95,
        bootstrap_iterations: BOOTSTRAP_ITERATIONS,
        friedman,
        pairwise_policy: "Pairwise Wilcoxon signed-rank tests are run only when the Friedman test is significant, p-values use Holm correction.",
        pairwise_wilcoxon: pairwise,
    })
}

/** Computes the Friedman test statistic and Kendall's W for the given blocks of paired scores. */
fn friedman_metrics(blocks: &[Vec<f64>]) -> Result<(f64, f64), String> {
    if blocks.is_empty() {
        return Err("Friedman test requires at least one paired case".to_string());
    }

    let model_count = blocks[0].len();
    if model_count < 2 || blocks.iter().any(|block| block.len() != model_count) {
        return Err("Friedman test requires equally sized paired model scores".to_string());
    }

    let mut rank_sums = vec![0.0; model_count];
    let mut tie_sum = 0.0;
    for block in blocks {
        let (ranks, ties) = average_ranks(block);
        for (index, rank) in ranks.into_iter().enumerate() {
            rank_sums[index] += rank;
        }
        tie_sum += ties
            .into_iter()
            .map(|size| (size.pow(3) - size) as f64)
            .sum::<f64>();
    }
    let n = blocks.len() as f64;
    let k = model_count as f64;
    let uncorrected = 12.0 / (n * k * (k + 1.0))
        * rank_sums.iter().map(|sum| sum * sum).sum::<f64>()
        - 3.0 * n * (k + 1.0);
    let correction = 1.0 - tie_sum / (n * (k.powi(3) - k));
    let statistic = if correction > 0.0 {
        (uncorrected / correction).max(0.0)
    } else {
        0.0
    };
    let kendalls_w = (statistic / (n * (k - 1.0))).clamp(0.0, 1.0);

    Ok((statistic, kendalls_w))
}

/**
 * Calculates the average ranks for the given values, accounting for ties.
 *
 * Ranks are assigned such that the smallest value gets rank 1, the second smallest gets rank 2, and so on.
 * Tied values receive the average of the ranks they would have received if there were no ties.
 *
 * # Returns
 * A tuple containing the ranks and a vector of tie sizes.
 */
fn average_ranks(values: &[f64]) -> (Vec<f64>, Vec<usize>) {
    let mut indexed = values.iter().copied().enumerate().collect::<Vec<_>>();
    indexed.sort_by(|left, right| left.1.partial_cmp(&right.1).unwrap_or(Ordering::Equal));
    let mut ranks = vec![0.0; values.len()];
    let mut ties = Vec::new();
    let mut start = 0;
    while start < indexed.len() {
        let mut end = start + 1;
        while end < indexed.len() && indexed[end].1 == indexed[start].1 {
            end += 1;
        }
        let rank = ((start + 1 + end) as f64) / 2.0;
        for &(original, _) in &indexed[start..end] {
            ranks[original] = rank;
        }
        if end - start > 1 {
            ties.push(end - start);
        }
        start = end;
    }

    (ranks, ties)
}

/** Calculates the Wilcoxon signed-rank test result for the given paired differences between two models. */
fn wilcoxon_result(
    model_a: &str,
    model_b: &str,
    pairs: &[(f64, f64)],
    seed: u64,
) -> WilcoxonResult {
    let differences = pairs
        .iter()
        .map(|(left, right)| left - right)
        .collect::<Vec<_>>();
    let (positive, negative, p_value, rank_biserial, non_zero) = wilcoxon_metrics(&differences);
    let (median_samples, effect_samples) =
        bootstrap_pair_effects(&differences, seed, BOOTSTRAP_ITERATIONS);

    WilcoxonResult {
        model_a: model_a.to_string(),
        model_b: model_b.to_string(),
        paired_case_count: pairs.len(),
        non_zero_difference_count: non_zero,
        median_difference_a_minus_b: median(&differences).unwrap_or_default(),
        median_difference_ci_95: percentile_interval(&median_samples),
        positive_rank_sum: positive,
        negative_rank_sum: negative,
        raw_p_value: p_value,
        holm_adjusted_p_value: p_value,
        rank_biserial_correlation: rank_biserial,
        rank_biserial_ci_95: percentile_interval(&effect_samples),
        significant_after_holm: false,
    }
}

/**
 * Computes the Wilcoxon signed-rank test metrics for the given differences.
 *
 * # Returns
 * A tuple containing the positive rank sum, negative rank sum, p-value, rank-biserial correlation
 * and the count of non-zero differences.
 */
fn wilcoxon_metrics(differences: &[f64]) -> (f64, f64, f64, f64, usize) {
    let non_zero = differences
        .iter()
        .copied()
        .filter(|difference| *difference != 0.0)
        .collect::<Vec<_>>();
    if non_zero.is_empty() {
        return (0.0, 0.0, 1.0, 0.0, 0);
    }

    let absolute = non_zero
        .iter()
        .map(|difference| difference.abs())
        .collect::<Vec<_>>();
    let (ranks, ties) = average_ranks(&absolute);
    let mut positive = 0.0;
    let mut negative = 0.0;
    for (difference, rank) in non_zero.iter().zip(ranks) {
        if *difference > 0.0 {
            positive += rank;
        } else {
            negative += rank;
        }
    }
    let n = non_zero.len() as f64;
    let expected = n * (n + 1.0) / 4.0;
    let tie_correction = ties
        .into_iter()
        .map(|size| {
            let size = size as f64;
            size.powi(3) - size
        })
        .sum::<f64>()
        / 48.0;
    let variance = n * (n + 1.0) * (2.0 * n + 1.0) / 24.0 - tie_correction;
    let z = if variance > 0.0 {
        ((positive - expected).abs() - 0.5).max(0.0) / variance.sqrt()
    } else {
        0.0
    };
    let p_value = (2.0 * (1.0 - normal_cdf(z))).clamp(0.0, 1.0);
    let total = positive + negative;
    let rank_biserial = if total > 0.0 {
        (positive - negative) / total
    } else {
        0.0
    };

    (positive, negative, p_value, rank_biserial, non_zero.len())
}

/**
 * Approximates the standard normal cumulative distribution for a non-negative z-score
 * using the Abramowitz-Stegun polynomial. Its fixed coefficients are a numerical fit,
 * the Wilcoxon calculation uses the result to obtain a two-sided p-value without
 * adding a statistics-library dependency.
 */
fn normal_cdf(value: f64) -> f64 {
    let value = value.abs();
    let t = 1.0 / (1.0 + 0.2316419 * value);
    let polynomial = t
        * (0.319381530
            + t * (-0.356563782 + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
    let density = (-value * value / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt();

    1.0 - density * polynomial
}

/** Applies the Holm-Bonferroni correction to a list of Wilcoxon test results. */
fn apply_holm_correction(results: &mut [WilcoxonResult]) {
    let mut order = (0..results.len()).collect::<Vec<_>>();
    order.sort_by(|left, right| {
        results[*left]
            .raw_p_value
            .partial_cmp(&results[*right].raw_p_value)
            .unwrap_or(Ordering::Equal)
    });
    let mut previous = 0.0_f64;
    let result_count = results.len();
    for (rank, index) in order.into_iter().enumerate() {
        let adjusted = ((result_count - rank) as f64 * results[index].raw_p_value)
            .min(1.0)
            .max(previous);
        results[index].holm_adjusted_p_value = adjusted;
        results[index].significant_after_holm = adjusted < SIGNIFICANCE_LEVEL;
        previous = adjusted;
    }
}

/**
 * Uses bootstrap resampling to approximate the distribution of the Friedman test statistic.
 * Calculates the Friedman metrics for each bootstrap sample.
 */
fn bootstrap_friedman_w(
    paired: &[Vec<f64>],
    seed: u64,
    iterations: usize,
) -> Result<Vec<f64>, String> {
    let mut rng = DeterministicRng::new(seed);
    let mut values = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let sample = (0..paired.len())
            .map(|_| paired[rng.index(paired.len())].clone())
            .collect::<Vec<_>>();
        values.push(friedman_metrics(&sample)?.1);
    }

    Ok(values)
}

/**
 * Uses bootstrap resampling to approximate the distribution of pairwise effects.
 * Calculates the median and Wilcoxon effect size for each bootstrap sample.
 */
fn bootstrap_pair_effects(
    differences: &[f64],
    seed: u64,
    iterations: usize,
) -> (Vec<f64>, Vec<f64>) {
    let mut rng = DeterministicRng::new(seed);
    let mut medians = Vec::with_capacity(iterations);
    let mut effects = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let sample = (0..differences.len())
            .map(|_| differences[rng.index(differences.len())])
            .collect::<Vec<_>>();
        medians.push(median(&sample).unwrap_or_default());
        effects.push(wilcoxon_metrics(&sample).3);
    }

    (medians, effects)
}

/**
 * Returns the 2.5th and 97.5th percentile values of the given slice of values,
 * effectively providing a 95% confidence interval (the middle 95% of the samples remain).
 */
fn percentile_interval(values: &[f64]) -> [f64; 2] {
    if values.is_empty() {
        return [0.0, 0.0];
    }

    let mut values = values.to_vec();
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let last = values.len() - 1;

    [
        values[((last as f64 * 0.025).round() as usize).min(last)],
        values[((last as f64 * 0.975).round() as usize).min(last)],
    ]
}

fn deterministic_seed(label: &str) -> u64 {
    let hash = sha256_bytes(label.as_bytes());
    u64::from_str_radix(&hash[..16], 16).unwrap_or(1)
}

/**
 * Renders the evaluation report as a Markdown string.
 * Includes sections for models, environment, human evaluation, statistics, chart visualizations and notes.
 */
fn render_report(
    manifest: &Value,
    models: &[ModelInfo],
    automatic: &[AutomaticRow],
    human: &[HumanRow],
    statistics: &StatisticalAnalysis,
) -> String {
    let mut report = String::new();
    report.push_str("# Thesis model evaluation report\n\n");
    report.push_str(&format!(
        "- Run: `{}`\n",
        markdown(manifest_run_id(manifest))
    ));
    if let Some(commit) = manifest.pointer("/git/commit").and_then(Value::as_str) {
        report.push_str(&format!("- Git commit: `{}`\n", markdown(commit)));
    }
    if let Some(value) = manifest.get("started_at_utc").and_then(Value::as_str) {
        report.push_str(&format!("- Run started: `{}`\n", markdown(value)));
    }
    report.push_str(&format!(
        "- Report generated: `{}`\n",
        statistics.generated_at_utc
    ));
    report.push_str(&format!(
        "- Primary outputs: {} automatic, {} human-scored\n\n",
        automatic.len(),
        human.len()
    ));

    report.push_str("## Models and environment\n\n");
    report.push_str("| Model | Parameters | Quantization | Backend/device |\n|---|---:|---|---|\n");
    for model in models {
        let quantization = manifest_model_field(manifest, &model.id, "quantization");
        let compute = manifest_compute(manifest, &model.id);
        report.push_str(&format!(
            "| {} | {}B | {} | {} |\n",
            markdown(&model.display_name),
            format_number(model.parameter_billions),
            markdown(&quantization),
            markdown(&compute)
        ));
    }
    if let Some(cpu) = manifest.pointer("/environment/cpu").and_then(Value::as_str) {
        report.push_str(&format!("\nHost CPU: {}. ", markdown(cpu)));
    }
    if let Some(memory) = manifest
        .pointer("/environment/total_memory_bytes")
        .and_then(Value::as_u64)
    {
        report.push_str(&format!("System memory: {}.\n", format_bytes(memory)));
    } else {
        report.push('\n');
    }

    report.push_str("\n## Human evaluation\n\n");
    report.push_str("Scores use the blinded primary-rater scale: 1 = unusable, 2 = partially correct, 3 = correct and sufficiently complete.\n\n");
    report.push_str(
        "| Model | n | Scores (1 / 2 / 3) | Mean | Median |\n|---|---:|---:|---:|---:|\n",
    );
    for model in models {
        let aggregate = aggregate_human(human.iter().filter(|row| row.model_id == model.id))
            .expect("validated models have human rows");
        report.push_str(&format!(
            "| {} | {} | {} / {} / {} | {} | {} |\n",
            markdown(&model.display_name),
            aggregate.count,
            aggregate.score_counts[0],
            aggregate.score_counts[1],
            aggregate.score_counts[2],
            format_number(aggregate.mean),
            format_number(aggregate.median)
        ));
    }

    report.push_str("\n### Human results by category\n\n");
    report.push_str(
        "| Category | Model | n | Scores (1 / 2 / 3) | Mean | Median |\n|---|---|---:|---:|---:|---:|\n",
    );
    for category in HUMAN_CATEGORIES {
        for model in models {
            if let Some(aggregate) = aggregate_human(
                human
                    .iter()
                    .filter(|row| row.model_id == model.id && row.category == category),
            ) {
                report.push_str(&format!(
                    "| {} | {} | {} | {} / {} / {} | {} | {} |\n",
                    category_label(category),
                    markdown(&model.display_name),
                    aggregate.count,
                    aggregate.score_counts[0],
                    aggregate.score_counts[1],
                    aggregate.score_counts[2],
                    format_number(aggregate.mean),
                    format_number(aggregate.median)
                ));
            }
        }
    }

    report.push_str("\n## Automatic evaluation\n\n");
    report.push_str("Required-fact and forbidden-claim values are deterministic lexical proxies, not semantic human judgments.\n\n");
    report.push_str("| Model | Routing | Dataset | Query validity | Schema | Required facts | Forbidden matches | Failure | Truncation |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    for model in models {
        let aggregate =
            aggregate_automatic(automatic.iter().filter(|row| row.model_id == model.id));
        report.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            markdown(&model.display_name),
            format_bool_rate(&aggregate.routing),
            format_bool_rate(&aggregate.dataset),
            format_bool_rate(&aggregate.query),
            format_bool_rate(&aggregate.schema),
            format_count_rate(aggregate.required_covered, aggregate.required_total),
            aggregate.forbidden_matches,
            format_count_rate(aggregate.failures, aggregate.count),
            format_bool_rate(&aggregate.truncations)
        ));
    }

    report.push_str("\n### Automatic results by category\n\n");
    report.push_str("| Category | Model | Routing | Dataset | Query validity | Schema | Required facts | Forbidden | Failure |\n|---|---|---:|---:|---:|---:|---:|---:|---:|\n");
    let categories = automatic
        .iter()
        .map(|row| row.category.as_str())
        .collect::<BTreeSet<_>>();
    for category in categories {
        for model in models {
            let aggregate = aggregate_automatic(
                automatic
                    .iter()
                    .filter(|row| row.model_id == model.id && row.category == category),
            );
            report.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                category_label(category),
                markdown(&model.display_name),
                format_bool_rate(&aggregate.routing),
                format_bool_rate(&aggregate.dataset),
                format_bool_rate(&aggregate.query),
                format_bool_rate(&aggregate.schema),
                format_count_rate(aggregate.required_covered, aggregate.required_total),
                aggregate.forbidden_matches,
                format_count_rate(aggregate.failures, aggregate.count)
            ));
        }
    }

    report.push_str("\n## Performance\n\n");
    report.push_str("| Model | Median generation | p95 generation | Median tokens/s | Cold load | Peak memory |\n|---|---:|---:|---:|---:|---:|\n");
    for model in models {
        let aggregate =
            aggregate_automatic(automatic.iter().filter(|row| row.model_id == model.id));
        report.push_str(&format!(
            "| {} | {} ms | {} ms | {} | {} ms | {} |\n",
            markdown(&model.display_name),
            format_optional(median(&aggregate.generation_ms)),
            format_optional(percentile_nearest_rank(&aggregate.generation_ms, 0.95)),
            format_optional(median(&aggregate.tokens_per_second)),
            format_optional(median(&aggregate.cold_load_ms)),
            aggregate
                .peak_memory_bytes
                .map(format_bytes)
                .unwrap_or_else(|| "-".to_string())
        ));
    }

    report.push_str("\n## Paired ordinal analysis\n\n");
    let friedman = &statistics.friedman;
    report.push_str(&format!(
        "The prespecified Friedman test used {} paired cases across the three models: χ²(2) = {}, p = {}, Kendall’s W = {} (95% bootstrap CI [{}, {}]).\n\n",
        friedman.paired_case_count,
        format_number(friedman.statistic),
        format_probability(friedman.p_value),
        format_number(friedman.kendalls_w),
        format_number(friedman.kendalls_w_ci_95[0]),
        format_number(friedman.kendalls_w_ci_95[1])
    ));
    if statistics.pairwise_wilcoxon.is_empty() {
        report.push_str("The Friedman test was not significant at α = 0.05, so the prespecified pairwise Wilcoxon tests were not run.\n");
    } else {
        report.push_str("| Comparison (A - B) | n | Median difference [95% CI] | Rank-biserial r [95% CI] | Raw p | Holm p |\n|---|---:|---:|---:|---:|---:|\n");
        for result in &statistics.pairwise_wilcoxon {
            report.push_str(&format!(
                "| `{}` - `{}` | {} | {} [{}, {}] | {} [{}, {}] | {} | {} |\n",
                markdown(&result.model_a),
                markdown(&result.model_b),
                result.paired_case_count,
                format_number(result.median_difference_a_minus_b),
                format_number(result.median_difference_ci_95[0]),
                format_number(result.median_difference_ci_95[1]),
                format_number(result.rank_biserial_correlation),
                format_number(result.rank_biserial_ci_95[0]),
                format_number(result.rank_biserial_ci_95[1]),
                format_probability(result.raw_p_value),
                format_probability(result.holm_adjusted_p_value)
            ));
        }
    }

    report.push_str("\n## Charts\n\n");
    report.push_str("![Human quality versus generation speed](charts/quality-vs-speed.svg)\n\n");
    report.push_str("![Human quality versus model size](charts/quality-vs-model-size.svg)\n\n");
    report.push_str("![Human score by category](charts/human-score-by-category.svg)\n\n");

    report.push_str("## Method notes\n\n");
    report.push_str("- Models were evaluated sequentially using the same frozen cases and deterministic per-case seeds.\n");
    report.push_str("- Human comparisons use `rater_1_score`, secondary ratings are reserved for inter-rater reliability.\n");
    report.push_str("- Pairwise Wilcoxon tests use a tie-corrected normal approximation and Holm-adjusted p-values.\n");
    report.push_str(&format!(
        "- Confidence intervals use {} deterministic paired bootstrap resamples.\n",
        statistics.bootstrap_iterations
    ));
    report.push_str("- Peak memory is the maximum process-memory sample observed after an evaluated request, not a continuous profiler maximum.\n");

    report
}

/** Returns the value of a specific field for a given model from the manifest, or "unknown" if not found. */
fn manifest_model_field(manifest: &Value, model_id: &str, field: &str) -> String {
    manifest
        .get("models")
        .and_then(Value::as_array)
        .and_then(|models| {
            models
                .iter()
                .find(|model| model.get("id").and_then(Value::as_str) == Some(model_id))
        })
        .and_then(|model| model.get(field))
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string()
}

/**
 * Returns a human-readable string describing the compute configuration for a given model from the manifest,
 * or "unknown" if not found.
 */
fn manifest_compute(manifest: &Value, model_id: &str) -> String {
    let Some(compute) = manifest
        .get("compute")
        .and_then(Value::as_array)
        .and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry.get("model_id").and_then(Value::as_str) == Some(model_id))
        })
    else {
        return "unknown".to_string();
    };
    let backends = json_string_array(compute.get("backends"));
    let devices = json_string_array(compute.get("devices"));

    [backends, devices]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

/** Converts a JSON array of strings into a comma-separated string. */
fn json_string_array(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

/** Generates a scatter chart comparing human quality against model generation speed. */
fn quality_speed_chart(
    models: &[ModelInfo],
    automatic: &[AutomaticRow],
    human: &[HumanRow],
) -> String {
    let points = models
        .iter()
        .enumerate()
        .filter_map(|(index, model)| {
            let auto = aggregate_automatic(automatic.iter().filter(|row| row.model_id == model.id));
            let human = aggregate_human(human.iter().filter(|row| row.model_id == model.id))?;
            Some(ChartPoint {
                x: median(&auto.tokens_per_second)?,
                y: human.median,
                label: model.display_name.clone(),
                color: MODEL_COLORS[index].to_string(),
            })
        })
        .collect::<Vec<_>>();

    scatter_chart(
        "Human quality versus generation speed",
        "Median generated tokens per second",
        &points,
    )
}

/** Generates a scatter chart comparing human quality against model parameter size. */
fn quality_size_chart(models: &[ModelInfo], human: &[HumanRow]) -> String {
    let points = models
        .iter()
        .enumerate()
        .filter_map(|(index, model)| {
            let human = aggregate_human(human.iter().filter(|row| row.model_id == model.id))?;
            Some(ChartPoint {
                x: model.parameter_billions,
                y: human.median,
                label: model.display_name.clone(),
                color: MODEL_COLORS[index].to_string(),
            })
        })
        .collect::<Vec<_>>();

    scatter_chart(
        "Human quality versus model size",
        "Model parameters (billions)",
        &points,
    )
}

/**
 * Generates an SVG scatter chart given a title, x-axis label, and a list of chart points.
 *
 * # Returns
 * A string containing the SVG representation of the scatter chart.
 */
fn scatter_chart(title: &str, x_label: &str, points: &[ChartPoint]) -> String {
    let width = 900.0;
    let height = 520.0;
    let left = 90.0;
    let right = 840.0;
    let top = 70.0;
    let bottom = 430.0;
    let min_x = points
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = points
        .iter()
        .map(|point| point.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let span = (max_x - min_x).max(1.0);
    let low_x = (min_x - span * 0.12).max(0.0);
    let high_x = max_x + span * 0.12;
    let map_x = |value: f64| left + (value - low_x) / (high_x - low_x) * (right - left);
    let map_y = |value: f64| bottom - (value - 1.0) / 2.0 * (bottom - top);
    let mut svg = svg_start(width, height, title);
    svg.push_str(&format!(
        "<text x=\"450\" y=\"32\" text-anchor=\"middle\" class=\"title\">{}</text>",
        xml(title)
    ));

    for score in 1..=3 {
        let y = map_y(score as f64);
        svg.push_str(&format!(
            "<line x1=\"{left}\" y1=\"{y}\" x2=\"{right}\" y2=\"{y}\" class=\"grid\"/><text x=\"72\" y=\"{}\" text-anchor=\"end\">{score}</text>",
            y + 5.0
        ));
    }
    svg.push_str(&format!(
        "<line x1=\"{left}\" y1=\"{top}\" x2=\"{left}\" y2=\"{bottom}\" class=\"axis\"/><line x1=\"{left}\" y1=\"{bottom}\" x2=\"{right}\" y2=\"{bottom}\" class=\"axis\"/>"
    ));

    for step in 0..=4 {
        let value = low_x + (high_x - low_x) * step as f64 / 4.0;
        let x = map_x(value);
        svg.push_str(&format!(
            "<line x1=\"{x}\" y1=\"{bottom}\" x2=\"{x}\" y2=\"{}\" class=\"tick\"/><text x=\"{x}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
            bottom + 6.0,
            bottom + 24.0,
            format_number(value)
        ));
    }

    for point in points {
        let x = map_x(point.x);
        let y = map_y(point.y);
        svg.push_str(&format!(
            "<circle cx=\"{x}\" cy=\"{y}\" r=\"8\" fill=\"{}\"/><text x=\"{}\" y=\"{}\" class=\"label\">{} ({}, {})</text>",
            point.color,
            x + 12.0,
            y - 10.0,
            xml(&point.label),
            format_number(point.x),
            format_number(point.y)
        ));
    }

    svg.push_str(&format!(
        "<text x=\"465\" y=\"495\" text-anchor=\"middle\">{}</text><text x=\"22\" y=\"250\" text-anchor=\"middle\" transform=\"rotate(-90 22 250)\">Median human score</text></svg>\n",
        xml(x_label)
    ));

    svg
}

/**
 * Generates an SVG bar chart showing the median human score for each category, grouped by model.
 *
 * # Returns
 * A string containing the SVG representation of the bar chart.
 */
fn category_chart(models: &[ModelInfo], human: &[HumanRow]) -> String {
    let width = 980.0;
    let height = 540.0;
    let left = 90.0;
    let right = 930.0;
    let top = 70.0;
    let bottom = 430.0;
    let group_width = (right - left) / HUMAN_CATEGORIES.len() as f64;
    let bar_width = 52.0;
    let map_y = |value: f64| bottom - (value / 3.0) * (bottom - top);
    let mut svg = svg_start(width, height, "Median human score by category");
    svg.push_str("<text x=\"490\" y=\"32\" text-anchor=\"middle\" class=\"title\">Median human score by category</text>");

    for score in 0..=3 {
        let y = map_y(score as f64);
        svg.push_str(&format!(
            "<line x1=\"{left}\" y1=\"{y}\" x2=\"{right}\" y2=\"{y}\" class=\"grid\"/><text x=\"72\" y=\"{}\" text-anchor=\"end\">{score}</text>",
            y + 5.0
        ));
    }

    for (category_index, category) in HUMAN_CATEGORIES.iter().enumerate() {
        let center = left + group_width * (category_index as f64 + 0.5);
        for (model_index, model) in models.iter().enumerate() {
            let value = aggregate_human(
                human
                    .iter()
                    .filter(|row| row.model_id == model.id && row.category == *category),
            )
            .map(|aggregate| aggregate.median)
            .unwrap_or(0.0);
            let x = center + (model_index as f64 - 1.0) * (bar_width + 8.0) - bar_width / 2.0;
            let y = map_y(value);
            svg.push_str(&format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"{bar_width}\" height=\"{}\" fill=\"{}\"/><text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
                bottom - y,
                MODEL_COLORS[model_index],
                x + bar_width / 2.0,
                y - 7.0,
                format_number(value)
            ));
        }
        svg.push_str(&format!(
            "<text x=\"{center}\" y=\"{}\" text-anchor=\"middle\" class=\"category\">{}</text>",
            bottom + 30.0,
            xml(&short_category_label(category))
        ));
    }

    for (index, model) in models.iter().enumerate() {
        let x = 235.0 + index as f64 * 230.0;
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"495\" width=\"14\" height=\"14\" fill=\"{}\"/><text x=\"{}\" y=\"507\">{}</text>",
            MODEL_COLORS[index],
            x + 20.0,
            xml(&model.display_name)
        ));
    }
    svg.push_str("</svg>\n");

    svg
}

/** Returns the initial SVG string with the specified width, height and title. */
fn svg_start(width: f64, height: f64, title: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" role=\"img\" aria-labelledby=\"title\"><title id=\"title\">{}</title><style>text{{font-family:Arial,sans-serif;font-size:13px;fill:#111827}}.title{{font-size:20px;font-weight:700}}.label{{font-weight:600}}.category{{font-size:12px}}.grid{{stroke:#d1d5db;stroke-width:1}}.axis{{stroke:#111827;stroke-width:1.5}}.tick{{stroke:#111827;stroke-width:1}}</style><rect width=\"100%\" height=\"100%\" fill=\"white\"/>",
        xml(title)
    )
}

/** Updates the run manifest after generating the evaluation report. */
fn update_manifest_after_report(
    run_directory: &Path,
    manifest: &mut Value,
    outputs: &[(&str, Vec<u8>)],
) -> Result<(), String> {
    let artifacts = manifest
        .get_mut("artifacts")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "run manifest has no artifacts object".to_string())?;
    artifacts.insert(
        "statistics".to_string(),
        Value::String(STATISTICS_FILE_NAME.to_string()),
    );
    artifacts.insert(
        "derived_artifacts_status".to_string(),
        Value::String("report_complete".to_string()),
    );
    artifacts.insert(
        "report_generated_at_utc".to_string(),
        Value::String(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)),
    );
    let checksums = artifacts
        .entry("derived_artifacts_sha256")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "manifest derived_artifacts_sha256 is not an object".to_string())?;
    for (relative_path, _) in outputs {
        let bytes = fs::read(run_directory.join(relative_path)).map_err(|error| {
            format!(
                "failed to checksum '{}': {error}",
                run_directory.join(relative_path).display()
            )
        })?;
        checksums.insert(
            (*relative_path).to_string(),
            Value::String(sha256_bytes(&bytes)),
        );
    }
    let path = run_directory.join(MANIFEST_FILE_NAME);
    let mut content = serde_json::to_vec_pretty(manifest)
        .map_err(|error| format!("failed to serialize '{}': {error}", path.display()))?;
    content.push(b'\n');

    replace_file(&path, &content)
}

/** Reads a CSV file from the given path and returns its contents as a `CsvTable`. */
fn read_csv(path: &Path) -> Result<CsvTable, String> {
    let content = fs::read_to_string(path)
        .map_err(|error| format!("failed to read '{}': {error}", path.display()))?;
    let mut rows = parse_csv(&content)?;
    if rows.is_empty() {
        return Err(format!("CSV '{}' is empty", path.display()));
    }

    let header = rows.remove(0);
    let mut unique = BTreeSet::new();
    if header.iter().any(|column| !unique.insert(column.as_str())) {
        return Err(format!("CSV '{}' has duplicate columns", path.display()));
    }

    for (index, row) in rows.iter().enumerate() {
        if row.len() != header.len() {
            return Err(format!(
                "CSV '{}', line {} has {} columns instead of {}",
                path.display(),
                index + 2,
                row.len(),
                header.len()
            ));
        }
    }

    Ok(CsvTable { header, rows })
}

/**
 * Parses the given CSV content into a vector of rows, where each row is a vector of strings.
 * Handles quoted fields and escaped quotes.
 *
 * # Returns
 * The parsed rows as a vector of vectors of strings, or an error if parsing fails.
 */
fn parse_csv(content: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = content.chars().peekable();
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
        return Err("CSV contains an unterminated quoted field".to_string());
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }

    Ok(rows)
}

/** Returns the value of the specified field in the given row, or an error if the field is missing. */
fn field(row: &[String], index: usize, line: usize) -> Result<&str, String> {
    row.get(index)
        .map(String::as_str)
        .ok_or_else(|| format!("CSV line {line} is missing column {index}"))
}

/** Returns the value of the specified required field in the given row, or an error if the field is missing or empty. */
fn required_field<'a>(
    row: &'a [String],
    index: usize,
    line: usize,
    name: &str,
) -> Result<&'a str, String> {
    let value = field(row, index, line)?;
    if value.trim().is_empty() {
        Err(format!("CSV line {line} has an empty {name}"))
    } else {
        Ok(value)
    }
}

/** Parses the given value as a boolean. Returns an error if the value is not "true" or "false". */
fn parse_bool(value: &str, line: usize, name: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("CSV line {line} has invalid boolean {name}")),
    }
}

/** Parses the given value as an optional boolean. Returns `None` if the value is empty, or an error if the value is not "true" or "false". */
fn parse_optional_bool(value: &str, line: usize, name: &str) -> Result<Option<bool>, String> {
    if value.is_empty() {
        Ok(None)
    } else {
        parse_bool(value, line, name).map(Some)
    }
}

/** Parses the given value as an optional number. Returns `None` if the value is empty, or an error if the value cannot be parsed. */
fn parse_optional_number<T: std::str::FromStr>(
    value: &str,
    line: usize,
    name: &str,
) -> Result<Option<T>, String> {
    if value.is_empty() {
        Ok(None)
    } else {
        value
            .parse::<T>()
            .map(Some)
            .map_err(|_| format!("CSV line {line} has invalid number {name}"))
    }
}

/** Parses the given value as an optional float. Returns `None` if the value is empty, or an error if the value cannot be parsed or is not finite. */
fn parse_optional_float(value: &str, line: usize, name: &str) -> Result<Option<f64>, String> {
    let value = parse_optional_number::<f64>(value, line, name)?;
    if value.is_some_and(|value| !value.is_finite()) {
        return Err(format!("CSV line {line} has non-finite number {name}"));
    }
    Ok(value)
}

fn write_new_file(path: &Path, content: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("failed to create '{}': {error}", path.display()))?;
    file.write_all(content)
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

fn format_bool_rate(values: &[bool]) -> String {
    if values.is_empty() {
        "-".to_string()
    } else {
        format_percent(values.iter().filter(|value| **value).count(), values.len())
    }
}

fn format_count_rate(numerator: usize, denominator: usize) -> String {
    if denominator == 0 {
        "-".to_string()
    } else {
        format_percent(numerator, denominator)
    }
}

fn format_percent(numerator: usize, denominator: usize) -> String {
    format!(
        "{:.1}% ({numerator}/{denominator})",
        100.0 * numerator as f64 / denominator as f64
    )
}

fn format_optional(value: Option<f64>) -> String {
    value.map(format_number).unwrap_or_else(|| "-".to_string())
}

fn format_number(value: f64) -> String {
    if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn format_probability(value: f64) -> String {
    if value < 0.0001 {
        format!("{value:.3e}")
    } else {
        format!("{value:.4}")
    }
}

fn format_bytes(value: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    format!("{:.2} GiB", value as f64 / GIB)
}

fn category_label(category: &str) -> &'static str {
    match category {
        "tool_routing" => "Tool routing",
        "query_planning_retrieval" => "Query planning and retrieval",
        "grounded_chat" => "Grounded telemetry chat",
        "session_analysis_coaching" => "Session analysis and coaching",
        "training_plan_personalization" => "Training plan personalization",
        _ => "Unknown category",
    }
}

fn short_category_label(category: &str) -> String {
    match category {
        "grounded_chat" => "Grounded chat",
        "session_analysis_coaching" => "Analysis/coaching",
        "training_plan_personalization" => "Training plan",
        _ => category,
    }
    .to_string()
}

/** Returns a markdown-safe version of the given string, escaping pipe characters and replacing newlines with spaces. */
fn markdown(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

/** Returns an XML-safe version of the given string, escaping special characters. */
fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friedman_detects_ordered_model_scores_and_handles_complete_ties() {
        let ordered = vec![vec![1.0, 2.0, 3.0]; 12];
        let (statistic, effect) = friedman_metrics(&ordered).unwrap();
        assert!(statistic > 20.0);
        assert_eq!(effect, 1.0);
        assert!((-statistic / 2.0).exp() < 0.001);

        let tied = vec![vec![3.0, 3.0, 3.0]; 12];
        assert_eq!(friedman_metrics(&tied).unwrap(), (0.0, 0.0));
    }

    #[test]
    fn wilcoxon_and_holm_preserve_direction_and_monotonic_adjustment() {
        let differences = vec![1.0; 20];
        let (positive, negative, p_value, effect, non_zero) = wilcoxon_metrics(&differences);
        assert!(positive > 0.0);
        assert_eq!(negative, 0.0);
        assert!(p_value < 0.001);
        assert_eq!(effect, 1.0);
        assert_eq!(non_zero, 20);

        let mut results = vec![
            test_wilcoxon("a", "b", 0.01),
            test_wilcoxon("a", "c", 0.03),
            test_wilcoxon("b", "c", 0.04),
        ];
        apply_holm_correction(&mut results);
        assert_eq!(results[0].holm_adjusted_p_value, 0.03);
        assert_eq!(results[1].holm_adjusted_p_value, 0.06);
        assert_eq!(results[2].holm_adjusted_p_value, 0.06);
    }

    #[test]
    fn report_generation_uses_only_the_supplied_temporary_run() {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("charts")).unwrap();
        fs::write(directory.path().join(MANIFEST_FILE_NAME), test_manifest()).unwrap();
        fs::write(
            directory.path().join(AUTOMATIC_SCORES_FILE_NAME),
            test_automatic_csv(),
        )
        .unwrap();
        fs::write(
            directory.path().join(HUMAN_SCORES_FILE_NAME),
            test_human_csv(),
        )
        .unwrap();

        generate_report(directory.path()).unwrap();
        let report = fs::read_to_string(directory.path().join(REPORT_FILE_NAME)).unwrap();
        assert!(report.contains("# Thesis model evaluation report"));
        assert!(report.contains("Paired ordinal analysis"));
        assert!(directory.path().join(STATISTICS_FILE_NAME).is_file());
        assert!(directory.path().join(QUALITY_SPEED_CHART).is_file());
        assert!(directory.path().join(QUALITY_SIZE_CHART).is_file());
        assert!(directory.path().join(CATEGORY_CHART).is_file());
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(directory.path().join(MANIFEST_FILE_NAME)).unwrap(),
        )
        .unwrap();
        assert_eq!(
            manifest["artifacts"]["derived_artifacts_status"],
            "report_complete"
        );
        assert!(generate_report(directory.path()).is_err());
    }

    /** Creates a `WilcoxonResult` with the given models and p-value. */
    fn test_wilcoxon(a: &str, b: &str, p: f64) -> WilcoxonResult {
        WilcoxonResult {
            model_a: a.to_string(),
            model_b: b.to_string(),
            paired_case_count: 10,
            non_zero_difference_count: 10,
            median_difference_a_minus_b: 0.0,
            median_difference_ci_95: [0.0, 0.0],
            positive_rank_sum: 0.0,
            negative_rank_sum: 0.0,
            raw_p_value: p,
            holm_adjusted_p_value: p,
            rank_biserial_correlation: 0.0,
            rank_biserial_ci_95: [0.0, 0.0],
            significant_after_holm: false,
        }
    }

    /** Creates a test manifest as a JSON string. */
    fn test_manifest() -> String {
        let models = [
            ("model-2b", "Model 2B", "2B"),
            ("model-4b", "Model 4B", "4B"),
            ("model-9b", "Model 9B", "9B"),
        ];
        serde_json::to_string_pretty(&serde_json::json!({
            "run_id": "test-run",
            "started_at_utc": "2026-11-19T10:00:00Z",
            "git": {"commit": "abc123"},
            "environment": {"cpu": "Test CPU", "total_memory_bytes": 17179869184_u64},
            "models": models.iter().map(|(id, display, size)| serde_json::json!({
                "id": id, "display_name": display, "parameter_count": size,
                "quantization": "Q4_K_M"
            })).collect::<Vec<_>>(),
            "compute": models.iter().map(|(id, _, _)| serde_json::json!({
                "model_id": id, "backends": ["cpu"], "devices": ["test"]
            })).collect::<Vec<_>>(),
            "artifacts": {
                "derived_artifacts_status": "human_ratings_finalized",
                "derived_artifacts_sha256": {}
            }
        }))
        .unwrap()
    }

    /** Creates a test CSV string for automatic evaluation results. */
    fn test_automatic_csv() -> String {
        let mut csv = "model_id,category,schema_success,routing_correct,dataset_correct,query_plan_valid,required_facts_covered,required_facts_total,forbidden_claim_matches,failure,truncated,generation_duration_ms,tokens_per_second,cold_load_duration_ms,process_memory_bytes\n".to_string();
        for (index, model) in ["model-2b", "model-4b", "model-9b"].iter().enumerate() {
            csv.push_str(&format!(
                "{model},grounded_chat,,,,,1,1,0,false,false,{},{},{},{}\n",
                100 + index * 100,
                80 - index * 20,
                if index == 0 { "50" } else { "" },
                1_000_000_000_u64 + index as u64 * 100_000_000
            ));
        }

        csv
    }

    /** Creates a test CSV string for human evaluation results. */
    fn test_human_csv() -> String {
        let mut csv = "blind_id,model_id,case_id,category,difficulty,attempt,rater_1_score,rater_1_notes,rater_2_score,rater_2_notes\n".to_string();
        for (model_index, model) in ["model-2b", "model-4b", "model-9b"].iter().enumerate() {
            for case in 1..=4 {
                csv.push_str(&format!(
                    "B{model_index}{case},{model},case-{case},grounded_chat,straightforward,1,{},,,\n",
                    model_index + 1
                ));
            }
        }

        csv
    }
}
