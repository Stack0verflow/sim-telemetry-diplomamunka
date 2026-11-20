use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::{json, Value};
use sysinfo::{get_current_pid, System};

use super::artifacts::{deterministic_seed, sha256_bytes, RunArtifacts};
use super::report;
use super::scoring;
use super::{
    EvaluationCase, EvaluationCaseSet, EvaluationCategory, EvaluationFixture, EvaluationFixtureSet,
};
use crate::{
    ai_chat::{bound_evaluation_tool_result, validate_evaluation_chat_history},
    evaluation::artifacts,
    local_ai::{
        prompts::{
            build_analysis_request_v1, build_chat_grounded_request_v2,
            build_chat_query_planner_request_v2, build_chat_router_request_v2,
            build_training_plan_request_v1, parse_analysis_output_v1, parse_chat_query_output_v2,
            parse_chat_router_output_v2, parse_training_plan_output_v1, AnalysisPromptInputV1,
            ChatDatasetV2, ChatGroundedPromptInputV2, ChatQueryIntentV2,
            ChatQueryPlannerPromptInputV2, ChatRouterPromptInputV2, ChatToolResult, ChatTurnRoleV1,
            ChatTurnV1, TrainingPlanPromptInputV1,
        },
        AiEngineError, AiGenerationRequest, AiGenerationResult, LocalAiState,
    },
    local_model::{
        model_by_id, verify_evaluation_model_artifact, ModelDescriptor, SelectedModelIdentity,
    },
    query::ai_data,
};

const DEFAULT_TIME_LOCAL: &str = "2026-09-15T18:30:00+02:00";

#[derive(Debug)]
struct CliConfig {
    model_ids: Vec<String>,
    model_paths: HashMap<String, PathBuf>,
    cases_path: PathBuf,
    fixtures_path: PathBuf,
    output_root: PathBuf,
    attempts: u32,
    hardware_acceleration: bool,
    dry_run: bool,
}

impl CliConfig {
    /** Parses the CLI arguments into a `CliConfig` instance. */
    fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut arguments = arguments.into_iter();
        let mut model_ids = None;
        let mut model_paths = HashMap::new();
        let mut cases_path = None;
        let mut fixtures_path = None;
        let mut output_root = None;
        let mut attempts = 1_u32;
        let mut hardware_acceleration = true;
        let mut dry_run = false;

        while let Some(argument) = arguments.next() {
            let argument = argument
                .to_str()
                .ok_or_else(|| "CLI arguments must be valid UTF-8".to_string())?;
            let next_value = |arguments: &mut dyn Iterator<Item = OsString>, name: &str| {
                arguments
                    .next()
                    .ok_or_else(|| format!("{name} requires a value"))
            };
            match argument {
                "--help" | "-h" => {
                    println!("{}", usage());
                    return Ok(None);
                }
                "--models" => {
                    let value = next_value(&mut arguments, "--models")?;
                    let value = value
                        .to_str()
                        .ok_or_else(|| "--models must be valid UTF-8".to_string())?;
                    let parsed = value
                        .split(',')
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string)
                        .collect::<Vec<_>>();
                    if parsed.is_empty() {
                        return Err("--models must contain at least one model ID".to_string());
                    }
                    model_ids = Some(parsed);
                }
                "--model-path" => {
                    let value = next_value(&mut arguments, "--model-path")?;
                    let value = value
                        .to_str()
                        .ok_or_else(|| "--model-path must be valid UTF-8".to_string())?;
                    let (model_id, path) = value
                        .split_once('=')
                        .ok_or_else(|| "--model-path must use MODEL_ID=PATH syntax".to_string())?;
                    if model_id.trim().is_empty() || path.trim().is_empty() {
                        return Err("--model-path must use MODEL_ID=PATH syntax".to_string());
                    }
                    if model_paths
                        .insert(model_id.trim().to_string(), PathBuf::from(path.trim()))
                        .is_some()
                    {
                        return Err(format!("duplicate --model-path for {model_id}"));
                    }
                }
                "--cases" => {
                    cases_path = Some(PathBuf::from(next_value(&mut arguments, "--cases")?));
                }
                "--fixtures" => {
                    fixtures_path = Some(PathBuf::from(next_value(&mut arguments, "--fixtures")?));
                }
                "--output" => {
                    output_root = Some(PathBuf::from(next_value(&mut arguments, "--output")?));
                }
                "--attempts" => {
                    let value = next_value(&mut arguments, "--attempts")?;
                    attempts = value
                        .to_str()
                        .and_then(|value| value.parse().ok())
                        .filter(|value| (1..=10).contains(value))
                        .ok_or_else(|| {
                            "--attempts must be an integer between 1 and 10".to_string()
                        })?;
                }
                "--hardware-acceleration" => {
                    let value = next_value(&mut arguments, "--hardware-acceleration")?;
                    hardware_acceleration = match value.to_str() {
                        Some("true") => true,
                        Some("false") => false,
                        _ => {
                            return Err("--hardware-acceleration must be true or false".to_string())
                        }
                    };
                }
                "--dry-run" => dry_run = true,
                unknown => return Err(format!("unknown argument {unknown}\n\n{}", usage())),
            }
        }

        let model_ids = model_ids.ok_or_else(|| "--models is required".to_string())?;
        let cases_path = cases_path.ok_or_else(|| "--cases is required".to_string())?;
        let output_root = output_root.ok_or_else(|| "--output is required".to_string())?;
        let fixtures_path = fixtures_path.unwrap_or_else(|| {
            cases_path
                .parent()
                .and_then(Path::parent)
                .unwrap_or_else(|| Path::new("evaluation"))
                .join("fixtures")
                .join("synthetic-v1.json")
        });

        let mut unique_models = HashSet::new();
        for model_id in &model_ids {
            if !unique_models.insert(model_id) {
                return Err(format!("duplicate model ID {model_id}"));
            }
            if model_by_id(model_id).is_none() {
                return Err(format!("unsupported model ID {model_id}"));
            }
        }
        for model_id in model_paths.keys() {
            if !unique_models.contains(model_id) {
                return Err(format!(
                    "--model-path was supplied for unselected model {model_id}"
                ));
            }
        }

        Ok(Some(Self {
            model_ids,
            model_paths,
            cases_path,
            fixtures_path,
            output_root,
            attempts,
            hardware_acceleration,
            dry_run,
        }))
    }
}

fn usage() -> &'static str {
    "Usage: model-eval --models ID[,ID...] --cases PATH --output RUN_ROOT [options]\n\
       model-eval --finalize-ratings RUN_DIRECTORY\n\
       model-eval --generate-report RUN_DIRECTORY\n\
Options:\n\
  --fixtures PATH                 Frozen fixture file (defaults beside the case set)\n\
  --model-path ID=PATH            Explicit GGUF path; repeat for multiple models\n\
  --output RUN_ROOT               Parent for immutable timestamp-and-commit run directories\n\
  --attempts 1..10                Attempts per case and model (default: 1)\n\
  --hardware-acceleration BOOL    Enable Vulkan/Metal with CPU fallback (default: true)\n\
  --dry-run                       Validate inputs and build every production prompt without inference\n\
  --finalize-ratings DIRECTORY    Validate ratings, unblind them and calculate rater agreement\n\
  --generate-report DIRECTORY     Generate statistical tables, charts and the thesis report\n\
Model paths may instead use SIM_TELEMETRY_MODEL_2B_PATH, _4B_PATH and _9B_PATH."
}

#[derive(Clone, Copy)]
enum ResultParser {
    Router,
    Query,
    Analysis,
    Training,
    Text,
}

#[derive(Serialize)]
struct EvaluationResultRecord {
    case_id: String,
    case_version: u32,
    category: String,
    difficulty: String,
    fixture_id: String,
    expected: super::EvaluationExpectation,
    model_id: String,
    model_revision: String,
    model_sha256: String,
    quantization: String,
    attempt: u32,
    requested_seed: u32,
    status: String,
    output: Option<String>,
    parsed_output: Option<Value>,
    error: Option<AiEngineError>,
    prompt_version: Option<String>,
    reasoning_mode: Option<String>,
    effective_sampling_seed: Option<u32>,
    total_duration_ms: Option<u64>,
    load_duration_ms: Option<u64>,
    prompt_evaluation_duration_ms: Option<u64>,
    generation_duration_ms: Option<u64>,
    prompt_tokens: Option<u32>,
    completion_tokens: Option<u32>,
    maximum_output_tokens: Option<u32>,
    tokens_per_second: Option<f64>,
    compute_backend: Option<crate::local_ai::LocalAiComputeBackend>,
    compute_device: Option<String>,
    cold_start: Option<bool>,
    process_memory_bytes: Option<u64>,
}

impl EvaluationResultRecord {
    fn failed(
        case: &EvaluationCase,
        model: &ModelDescriptor,
        attempt: u32,
        seed: u32,
        error: AiEngineError,
    ) -> Self {
        Self {
            case_id: case.id.clone(),
            case_version: case.version,
            category: case.category.as_str().to_string(),
            difficulty: case.difficulty.as_str().to_string(),
            fixture_id: case.fixture_id.clone(),
            expected: case.expected.clone(),
            model_id: model.id.to_string(),
            model_revision: model.source_revision.to_string(),
            model_sha256: model.sha256.to_string(),
            quantization: model.quantization.to_string(),
            attempt,
            requested_seed: seed,
            status: "generation_failed".to_string(),
            output: None,
            parsed_output: None,
            error: Some(error),
            prompt_version: None,
            reasoning_mode: None,
            effective_sampling_seed: None,
            total_duration_ms: None,
            load_duration_ms: None,
            prompt_evaluation_duration_ms: None,
            generation_duration_ms: None,
            prompt_tokens: None,
            completion_tokens: None,
            maximum_output_tokens: None,
            tokens_per_second: None,
            compute_backend: None,
            compute_device: None,
            cold_start: None,
            process_memory_bytes: None,
        }
    }

    fn completed(
        case: &EvaluationCase,
        model: &ModelDescriptor,
        attempt: u32,
        seed: u32,
        result: AiGenerationResult,
        parsed_output: Result<Value, AiEngineError>,
    ) -> Self {
        let (status, parsed_output, error) = match parsed_output {
            Ok(parsed) => ("completed".to_string(), Some(parsed), None),
            Err(error) => ("invalid_output".to_string(), None, Some(error)),
        };
        Self {
            case_id: case.id.clone(),
            case_version: case.version,
            category: case.category.as_str().to_string(),
            difficulty: case.difficulty.as_str().to_string(),
            fixture_id: case.fixture_id.clone(),
            expected: case.expected.clone(),
            model_id: model.id.to_string(),
            model_revision: model.source_revision.to_string(),
            model_sha256: model.sha256.to_string(),
            quantization: model.quantization.to_string(),
            attempt,
            requested_seed: seed,
            status,
            output: Some(result.text),
            parsed_output,
            error,
            prompt_version: Some(result.prompt_version),
            reasoning_mode: Some(result.reasoning_mode.as_str().to_string()),
            effective_sampling_seed: result.sampling_seed,
            total_duration_ms: Some(result.total_duration_ms),
            load_duration_ms: Some(result.load_duration_ms),
            prompt_evaluation_duration_ms: Some(result.prompt_evaluation_duration_ms),
            generation_duration_ms: Some(result.generation_duration_ms),
            prompt_tokens: Some(result.prompt_tokens),
            completion_tokens: Some(result.completion_tokens),
            maximum_output_tokens: None,
            tokens_per_second: Some(result.tokens_per_second),
            compute_backend: Some(result.compute_backend),
            compute_device: result.compute_device,
            cold_start: Some(result.cold_start),
            process_memory_bytes: None,
        }
    }
}

/**
 * Runs the model evaluation CLI with the specified arguments.
 *
 * # Parameters
 * - `arguments`: The command-line arguments to parse and use for the evaluation.
 *
 * # Returns
 * `Ok(())` if the evaluation completed successfully, or the error which occurred during the evaluation.
 */
pub fn run_cli(arguments: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let arguments = arguments.into_iter().collect::<Vec<_>>();
    if arguments.first().and_then(|argument| argument.to_str()) == Some("--finalize-ratings") {
        if arguments.len() != 2 {
            return Err("--finalize-ratings requires exactly one RUN_DIRECTORY".to_string());
        }
        let run_directory = PathBuf::from(&arguments[1]);
        scoring::finalize_human_ratings(&run_directory)?;
        println!(
            "Human ratings finalized: {}",
            run_directory
                .join(scoring::HUMAN_SCORES_FILE_NAME)
                .display()
        );
        return Ok(());
    }
    if arguments.first().and_then(|argument| argument.to_str()) == Some("--generate-report") {
        if arguments.len() != 2 {
            return Err("--generate-report requires exactly one RUN_DIRECTORY".to_string());
        }
        let run_directory = PathBuf::from(&arguments[1]);
        report::generate_report(&run_directory)?;
        println!(
            "Evaluation report generated: {}",
            run_directory.join(artifacts::REPORT_FILE_NAME).display()
        );
        return Ok(());
    }

    let Some(config) = CliConfig::parse(arguments)? else {
        return Ok(());
    };
    let (case_set, case_set_sha256): (EvaluationCaseSet, _) =
        read_json(&config.cases_path, "case set")?;
    let (fixture_set, fixture_set_sha256): (EvaluationFixtureSet, _) =
        read_json(&config.fixtures_path, "fixture set")?;
    validate_loaded_data(&case_set, &fixture_set)?;
    let fixtures = fixture_set
        .fixtures
        .iter()
        .map(|fixture| (fixture.id.as_str(), fixture))
        .collect::<HashMap<_, _>>();

    for case in &case_set.cases {
        let fixture = fixtures[case.fixture_id.as_str()];
        build_case_request(case, fixture)?;
    }
    if config.dry_run {
        println!(
            "Validated {} cases, {} fixtures and {} selected models. No inference was run.",
            case_set.cases.len(),
            fixture_set.fixtures.len(),
            config.model_ids.len()
        );
        return Ok(());
    }

    let model_paths = resolve_model_paths(&config)?;
    let models = config
        .model_ids
        .iter()
        .map(|model_id| model_by_id(model_id).expect("model IDs were validated"))
        .collect::<Vec<_>>();
    let mut artifacts = RunArtifacts::create(
        &config.output_root,
        &config.cases_path,
        &case_set,
        &case_set_sha256,
        &config.fixtures_path,
        &fixture_set,
        &fixture_set_sha256,
        &models,
        config.attempts,
        config.hardware_acceleration,
    )?;
    let result_path = artifacts.raw_results_path();
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&result_path)
        .map_err(|error| {
            format!(
                "failed to create raw results '{}': {error}",
                result_path.display()
            )
        });
    let file = match file {
        Ok(file) => file,
        Err(error) => {
            let _ = artifacts.fail(0, 0, 0, &error);
            return Err(error);
        }
    };
    let mut writer = BufWriter::new(file);
    let async_runtime = match tokio::runtime::Runtime::new()
        .map_err(|error| format!("failed to create async runtime: {error}"))
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = artifacts.fail(0, 0, 0, &error);
            return Err(error);
        }
    };
    let mut completed = 0_usize;
    let mut failed = 0_usize;
    let mut records_written = 0_usize;

    let evaluation_result = (|| -> Result<(), String> {
        for model_id in &config.model_ids {
            let model = model_by_id(model_id).expect("model IDs were validated");
            let model_path = model_paths[model_id].clone();
            let identity = SelectedModelIdentity {
                model_id: model.id.to_string(),
                model_revision: model.source_revision.to_string(),
                model_sha256: model.sha256.to_string(),
                quantization: model.quantization.to_string(),
                model_path,
            };
            let provenance = identity.provenance();
            let runtime = LocalAiState::new_for_evaluation(identity, config.hardware_acceleration)?;
            println!(
                "Evaluating {} with {} cases",
                model.display_name,
                case_set.cases.len()
            );

            for case in &case_set.cases {
                let fixture = fixtures[case.fixture_id.as_str()];
                for attempt in 1..=config.attempts {
                    let seed = deterministic_seed(&case.id, attempt);
                    let (request, parser) = build_case_request(case, fixture)?;
                    let maximum_output_tokens = request.maximum_output_tokens();
                    let mut record = match runtime
                        .submit(request.bind(provenance.clone(), Some(seed)))
                    {
                        Ok(handle) => match async_runtime.block_on(handle.result()) {
                            Ok(result) => {
                                artifacts.record_compute(
                                    model.id,
                                    Some(result.compute_backend),
                                    result.compute_device.as_deref(),
                                );
                                let parsed = parse_case_output(parser, &result.text);
                                if parsed.is_ok() {
                                    completed += 1;
                                } else {
                                    failed += 1;
                                }
                                EvaluationResultRecord::completed(
                                    case, model, attempt, seed, result, parsed,
                                )
                            }
                            Err(error) => {
                                failed += 1;
                                EvaluationResultRecord::failed(case, model, attempt, seed, error)
                            }
                        },
                        Err(error) => {
                            failed += 1;
                            EvaluationResultRecord::failed(case, model, attempt, seed, error)
                        }
                    };
                    record.maximum_output_tokens = Some(maximum_output_tokens);
                    record.process_memory_bytes = current_process_memory_bytes();
                    serde_json::to_writer(&mut writer, &record)
                        .map_err(|error| format!("failed to serialize a result: {error}"))?;
                    writer
                        .write_all(b"\n")
                        .map_err(|error| format!("failed to write a result: {error}"))?;
                    writer
                        .flush()
                        .map_err(|error| format!("failed to flush results: {error}"))?;
                    records_written += 1;
                }
            }
            let runtime_info = runtime.runtime_info();
            artifacts.record_compute(
                model.id,
                runtime_info.compute_backend,
                runtime_info.compute_device.as_deref(),
            );
            drop(runtime);
        }
        writer
            .get_ref()
            .sync_all()
            .map_err(|error| format!("failed to synchronize raw results: {error}"))?;
        let scoring_files =
            scoring::generate_scoring_artifacts(artifacts.directory(), &case_set, &fixture_set)?;
        artifacts.record_scoring_artifacts(&scoring_files)?;

        Ok(())
    })();

    if let Err(error) = evaluation_result {
        if let Err(manifest_error) = artifacts.fail(records_written, completed, failed, &error) {
            return Err(format!(
                "{error}; additionally failed to finalize the run manifest: {manifest_error}"
            ));
        }
        return Err(error);
    }
    artifacts.complete(records_written, completed, failed)?;

    println!(
        "Evaluation and automatic scoring finished: {completed} completed, {failed} failed, run: {}",
        artifacts.directory().display()
    );

    Ok(())
}

/** Returns the current process resident memory in bytes when the host exposes it. */
fn current_process_memory_bytes() -> Option<u64> {
    let pid = get_current_pid().ok()?;
    let system = System::new_all();
    system.process(pid).map(|process| process.memory())
}

/**
 * Reads and deserializes a JSON file into the specified type.
 *
 * # Parameters
 * - `path`: The path to the JSON file.
 * - `label`: A label used to describe the content being read.
 *
 * # Returns
 * A tuple containing the deserialized object and its SHA-256 checksum as a hexadecimal string.
 */
fn read_json<T: serde::de::DeserializeOwned>(
    path: &Path,
    label: &str,
) -> Result<(T, String), String> {
    let content = fs::read_to_string(path)
        .map_err(|error| format!("failed to read {label} '{}': {error}", path.display()))?;
    let checksum = sha256_bytes(content.as_bytes());
    let parsed = serde_json::from_str(&content)
        .map_err(|error| format!("invalid {label} '{}': {error}", path.display()))?;

    Ok((parsed, checksum))
}

/** Validates the loaded evaluation case set and fixture set. */
fn validate_loaded_data(
    case_set: &EvaluationCaseSet,
    fixture_set: &EvaluationFixtureSet,
) -> Result<(), String> {
    if case_set.schema_version != 1
        || case_set.case_set_id != "final-v1"
        || case_set.status != "frozen"
    {
        return Err("the case set is not frozen final-v1 schema version 1".to_string());
    }
    if fixture_set.schema_version != 1
        || fixture_set.fixture_set_id != case_set.fixture_set_id
        || fixture_set.status != "frozen"
        || fixture_set.created_at != case_set.created_at
    {
        return Err("the fixture set does not match the frozen case set".to_string());
    }
    if case_set.cases.len() != 100 {
        return Err(format!(
            "the final case set must contain 100 cases, found {}",
            case_set.cases.len()
        ));
    }

    let fixture_ids = fixture_set
        .fixtures
        .iter()
        .map(|fixture| fixture.id.as_str())
        .collect::<HashSet<_>>();
    if fixture_ids.len() != fixture_set.fixtures.len() {
        return Err("the fixture set contains duplicate IDs".to_string());
    }

    let fixtures = fixture_set
        .fixtures
        .iter()
        .map(|fixture| (fixture.id.as_str(), fixture))
        .collect::<HashMap<_, _>>();
    let mut case_ids = HashSet::new();
    let mut production_inputs = HashSet::new();
    for case in &case_set.cases {
        if !case_ids.insert(case.id.as_str()) {
            return Err(format!("duplicate case ID {}", case.id));
        }
        if case.version != 1 || !fixture_ids.contains(case.fixture_id.as_str()) {
            return Err(format!("{} has an invalid version or fixture", case.id));
        }
        if matches!(
            case.category,
            EvaluationCategory::SessionAnalysisCoaching
                | EvaluationCategory::TrainingPlanPersonalization
        ) {
            let input = case
                .input
                .as_object()
                .ok_or_else(|| format!("{} input must be an object", case.id))?;
            if input.len() != 1 || !input.contains_key("production_overrides") {
                return Err(format!(
                    "{} must contain only production_overrides so evaluator-only text is not silently ignored",
                    case.id
                ));
            }
            let overrides = &input["production_overrides"];
            if !overrides
                .as_object()
                .is_some_and(|overrides| !overrides.is_empty())
            {
                return Err(format!("{} has empty production_overrides", case.id));
            }
            let mut effective_input = fixtures[case.fixture_id.as_str()].data.clone();
            merge_json(&mut effective_input, overrides);
            let fingerprint = serde_json::to_string(&effective_input)
                .map_err(|error| format!("failed to fingerprint {}: {error}", case.id))?;
            if !production_inputs.insert((case.category, fingerprint)) {
                return Err(format!(
                    "{} duplicates another effective production prompt input",
                    case.id
                ));
            }
        }
    }

    Ok(())
}

/**
 * Resolves the file system paths for the models specified in the CLI configuration.
 *
 * # Parameters
 * - `config`: The CLI configuration containing model IDs and optional paths.
 *
 * # Returns
 * A `HashMap` mapping model IDs to their resolved paths if successful, or
 * an error if any model path could not be resolved or validated.
 */
fn resolve_model_paths(config: &CliConfig) -> Result<HashMap<String, PathBuf>, String> {
    let mut resolved = HashMap::new();
    for model_id in &config.model_ids {
        let model = model_by_id(model_id).expect("model IDs were validated");
        let path = config
            .model_paths
            .get(model_id)
            .cloned()
            .or_else(|| model_path_environment_variable(model.id).and_then(std::env::var_os).map(PathBuf::from))
            .ok_or_else(|| {
                format!(
                    "no path supplied for {}; use --model-path {}=PATH or set its SIM_TELEMETRY_MODEL_*_PATH variable",
                    model.display_name, model.id
                )
            })?;
        if !path.is_file() {
            return Err(format!("model path '{}' is not a file", path.display()));
        }
        if path.file_name().and_then(|name| name.to_str()) != Some(model.file_name) {
            return Err(format!(
                "{} must point to the pinned artifact named {}",
                model.display_name, model.file_name
            ));
        }
        println!("Verifying {}", model.display_name);
        verify_evaluation_model_artifact(&path, model)?;
        resolved.insert(model_id.clone(), path);
    }

    Ok(resolved)
}

fn model_path_environment_variable(model_id: &str) -> Option<&'static str> {
    match model_id {
        "qwen3.5-2b-q4-k-m" => Some("SIM_TELEMETRY_MODEL_2B_PATH"),
        "qwen3.5-4b-q4-k-m" => Some("SIM_TELEMETRY_MODEL_4B_PATH"),
        "qwen3.5-9b-q4-k-m" => Some("SIM_TELEMETRY_MODEL_9B_PATH"),
        _ => None,
    }
}

/** Builds an AI generation request and its corresponding result parser for the given evaluation case and fixture. */
fn build_case_request(
    case: &EvaluationCase,
    fixture: &EvaluationFixture,
) -> Result<(AiGenerationRequest, ResultParser), String> {
    let current_time_local = fixture_time(fixture);
    match case.category {
        EvaluationCategory::ToolRouting => {
            let turns =
                validate_evaluation_chat_history(case_turns(&case.input)?).map_err(engine_error)?;
            let request = build_chat_router_request_v2(&ChatRouterPromptInputV2 {
                current_time_local,
                turns,
                tool_results: Vec::new(),
            })
            .map_err(engine_error)?;
            Ok((request, ResultParser::Router))
        }
        EvaluationCategory::QueryPlanningRetrieval => {
            let dataset: ChatDatasetV2 = input_enum(&case.input, "dataset")?;
            let intent: ChatQueryIntentV2 = input_enum(&case.input, "intent")?;
            let comparison_ids = case
                .input
                .get("comparison_ids")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|error| format!("{} has invalid comparison_ids: {error}", case.id))?
                .unwrap_or_default();
            let turns = validate_evaluation_chat_history(query_turns(&case.input)?)
                .map_err(engine_error)?;
            let (fields, numeric_fields, time_fields) = ai_data::dataset_catalog(dataset);
            let request = build_chat_query_planner_request_v2(
                &ChatQueryPlannerPromptInputV2 {
                    current_time_local,
                    dataset,
                    intent,
                    comparison_ids,
                    turns,
                    tool_results: Vec::new(),
                },
                fields,
                numeric_fields,
                time_fields,
            )
            .map_err(engine_error)?;
            Ok((request, ResultParser::Query))
        }
        EvaluationCategory::GroundedChat => {
            let turns =
                validate_evaluation_chat_history(case_turns(&case.input)?).map_err(engine_error)?;
            let mut result = ChatToolResult {
                tool_name: fixture_tool_name(fixture).to_string(),
                arguments: json!({}),
                result: json!({"ok":true,"data":fixture.data}),
            };
            bound_evaluation_tool_result(&mut result).map_err(engine_error)?;
            let request = build_chat_grounded_request_v2(
                &ChatGroundedPromptInputV2 {
                    current_time_local,
                    turns,
                    tool_results: vec![result],
                },
                false,
            )
            .map_err(engine_error)?;
            Ok((request, ResultParser::Text))
        }
        EvaluationCategory::SessionAnalysisCoaching => {
            let input: AnalysisPromptInputV1 = production_input(case, fixture)?;
            let request = build_analysis_request_v1(&input).map_err(engine_error)?;
            Ok((request, ResultParser::Analysis))
        }
        EvaluationCategory::TrainingPlanPersonalization => {
            let input: TrainingPlanPromptInputV1 = production_input(case, fixture)?;
            let request = build_training_plan_request_v1(&input).map_err(engine_error)?;
            Ok((request, ResultParser::Training))
        }
    }
}

/** Extracts chat turns from a case input, validating the structure. */
fn case_turns(input: &Value) -> Result<Vec<ChatTurnV1>, String> {
    if let Some(turns) = input.get("turns") {
        return serde_json::from_value(turns.clone())
            .map_err(|error| format!("invalid chat turns: {error}"));
    }
    let question = input
        .get("question")
        .and_then(Value::as_str)
        .ok_or_else(|| "chat case requires question or turns".to_string())?;

    Ok(vec![ChatTurnV1 {
        role: ChatTurnRoleV1::User,
        content: question.to_string(),
    }])
}

/** Extracts query turns from a case input, validating the structure. */
fn query_turns(input: &Value) -> Result<Vec<ChatTurnV1>, String> {
    let question = input
        .get("question")
        .and_then(Value::as_str)
        .ok_or_else(|| "query case requires a question".to_string())?;
    let mut turns = Vec::new();
    if let Some(history) = input.get("history").and_then(Value::as_array) {
        for context in history {
            let context = context
                .as_str()
                .ok_or_else(|| "query history entries must be strings".to_string())?;
            turns.push(ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "Use the previously retrieved context.".to_string(),
            });
            turns.push(ChatTurnV1 {
                role: ChatTurnRoleV1::Assistant,
                content: context.to_string(),
            });
        }
    }
    turns.push(ChatTurnV1 {
        role: ChatTurnRoleV1::User,
        content: question.to_string(),
    });

    Ok(turns)
}

/** Extracts an enum value from the case input, validating the structure. */
fn input_enum<T: serde::de::DeserializeOwned>(input: &Value, field: &str) -> Result<T, String> {
    serde_json::from_value(
        input
            .get(field)
            .cloned()
            .ok_or_else(|| format!("case input requires {field}"))?,
    )
    .map_err(|error| format!("invalid {field}: {error}"))
}

/** Extracts production input from a case, applying any overrides and validating the structure. */
fn production_input<T: serde::de::DeserializeOwned>(
    case: &EvaluationCase,
    fixture: &EvaluationFixture,
) -> Result<T, String> {
    let mut value = fixture.data.clone();
    if let Some(overrides) = case.input.get("production_overrides") {
        merge_json(&mut value, overrides);
    }
    serde_json::from_value(value)
        .map_err(|error| format!("{} has invalid production input: {error}", case.id))
}

/**
 * Merges the `overrides` JSON object into the `target` JSON object recursively.
 *
 * If a key exists in both objects, the value from `overrides` will replace or merge with the value in `target`.
 * If a key exists only in `overrides`, it will be added to `target`.
 * For non-object values, the value from `overrides` will replace the value in `target`.
 */
fn merge_json(target: &mut Value, overrides: &Value) {
    match (target, overrides) {
        (Value::Object(target), Value::Object(overrides)) => {
            for (key, value) in overrides {
                if let Some(target_value) = target.get_mut(key) {
                    merge_json(target_value, value);
                } else {
                    target.insert(key.clone(), value.clone());
                }
            }
        }
        (target, overrides) => *target = overrides.clone(),
    }
}

/**
 * Extracts the local current time from the fixture, falling back to the default local time if not present.
 */
fn fixture_time(fixture: &EvaluationFixture) -> String {
    fixture
        .data
        .get("current_time_local")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_TIME_LOCAL)
        .to_string()
}

/** Returns the tool name associated with the fixture kind. */
fn fixture_tool_name(fixture: &EvaluationFixture) -> &'static str {
    match fixture.kind.as_str() {
        "derived_telemetry_snapshot" => "summarize_lap_telemetry",
        _ => "query_user_data",
    }
}

/**
 * Parses the output of a case using the specified result parser.
 *
 * Returns the parsed output on success, or an `AiEngineError` if parsing fails.
 */
fn parse_case_output(parser: ResultParser, text: &str) -> Result<Value, AiEngineError> {
    match parser {
        ResultParser::Router => {
            parse_chat_router_output_v2(text)?;
            serde_json::from_str(text).map_err(|_| invalid_output_error())
        }
        ResultParser::Query => {
            parse_chat_query_output_v2(text)?;
            serde_json::from_str(text).map_err(|_| invalid_output_error())
        }
        ResultParser::Analysis => {
            parse_analysis_output_v1(text)?;
            serde_json::from_str(text).map_err(|_| invalid_output_error())
        }
        ResultParser::Training => {
            parse_training_plan_output_v1(text)?;
            serde_json::from_str(text).map_err(|_| invalid_output_error())
        }
        ResultParser::Text => Ok(Value::String(text.to_string())),
    }
}

fn invalid_output_error() -> AiEngineError {
    AiEngineError::new(
        "invalid_evaluation_output",
        "The generated output could not be parsed for evaluation.",
        false,
    )
}

fn engine_error(error: AiEngineError) -> String {
    format!("{}: {}", error.code, error.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_the_documented_shape_and_rejects_duplicates() {
        let config = CliConfig::parse(
            [
                "--models",
                "qwen3.5-2b-q4-k-m,qwen3.5-4b-q4-k-m",
                "--cases",
                "evaluation/cases/final-v1.json",
                "--output",
                "evaluation/runs/test",
                "--dry-run",
            ]
            .into_iter()
            .map(OsString::from),
        )
        .unwrap()
        .unwrap();
        assert_eq!(config.model_ids.len(), 2);
        assert!(config.dry_run);
        assert!(config
            .fixtures_path
            .ends_with("evaluation/fixtures/synthetic-v1.json"));

        let error = CliConfig::parse(
            [
                "--models",
                "qwen3.5-4b-q4-k-m,qwen3.5-4b-q4-k-m",
                "--cases",
                "cases.json",
                "--output",
                "output",
            ]
            .into_iter()
            .map(OsString::from),
        )
        .unwrap_err();
        assert!(error.contains("duplicate model ID"));
    }

    #[test]
    fn frozen_cases_build_with_the_production_prompt_contracts() {
        let case_set: EvaluationCaseSet =
            serde_json::from_str(super::super::FINAL_CASE_SET).unwrap();
        let fixture_set: EvaluationFixtureSet =
            serde_json::from_str(super::super::FROZEN_FIXTURE_SET).unwrap();
        let fixtures = fixture_set
            .fixtures
            .iter()
            .map(|fixture| (fixture.id.as_str(), fixture))
            .collect::<HashMap<_, _>>();

        for case in &case_set.cases {
            build_case_request(case, fixtures[case.fixture_id.as_str()])
                .unwrap_or_else(|error| panic!("{}: {error}", case.id));
        }
    }

    #[test]
    fn production_overrides_are_recursive_and_do_not_mutate_the_fixture() {
        let fixture = json!({"session":{"conditions":"dry","laps":12}});
        let mut merged = fixture.clone();
        merge_json(&mut merged, &json!({"session":{"conditions":"wet"}}));
        assert_eq!(merged, json!({"session":{"conditions":"wet","laps":12}}));
        assert_eq!(fixture["session"]["conditions"], "dry");
    }
}
