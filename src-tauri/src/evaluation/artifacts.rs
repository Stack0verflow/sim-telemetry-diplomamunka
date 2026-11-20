use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sysinfo::System;

use super::{
    scoring::{
        AUTOMATIC_SCORES_FILE_NAME, BLINDED_OUTPUTS_FILE_NAME, BLIND_MAP_FILE_NAME,
        HUMAN_RATINGS_FILE_NAME, HUMAN_SCORES_FILE_NAME, SUMMARY_FILE_NAME,
    },
    EvaluationCaseSet, EvaluationFixtureSet,
};
use crate::{
    local_ai::{
        evaluation_runtime_settings,
        prompts::{
            ANALYSIS_PROMPT_VERSION, CHAT_GROUNDED_PROMPT_VERSION_V2,
            CHAT_QUERY_PLANNER_PROMPT_VERSION_V2, CHAT_TOOL_ROUTER_PROMPT_VERSION_V2,
            TRAINING_PLAN_PROMPT_VERSION,
        },
        LocalAiComputeBackend,
    },
    local_model::ModelDescriptor,
};

/** The filename for storing raw evaluation results. */
pub(super) const RAW_RESULTS_FILE_NAME: &str = "raw-results.jsonl";
/** The filename for storing the run manifest. */
pub(super) const MANIFEST_FILE_NAME: &str = "manifest.json";
/** The filename for storing the generated evaluation report. */
pub(super) const REPORT_FILE_NAME: &str = "report.md";
/** The filename for storing reproducible statistical test results. */
pub(super) const STATISTICS_FILE_NAME: &str = "statistics.json";
/** The relative directory for storing generated charts. */
pub(super) const CHARTS_DIRECTORY_PATH: &str = "charts/";

/** Records all metadata needed to reproduce one evaluation run. */
#[derive(Serialize)]
struct RunManifest {
    schema_version: u32,
    application_version: &'static str,
    run_id: String,
    status: String,
    started_at_utc: String,
    completed_at_utc: Option<String>,
    date_utc: String,
    git: GitManifest,
    case_set: InputSetManifest,
    fixture_set: InputSetManifest,
    environment: EnvironmentManifest,
    hardware_acceleration_enabled: bool,
    runtime: Value,
    models: Vec<ModelManifest>,
    prompt_versions: Vec<PromptManifest>,
    sampling: SamplingManifest,
    cold_warm_run_policy: String,
    compute: Vec<ModelComputeManifest>,
    execution: ExecutionManifest,
    artifacts: ArtifactManifest,
    failure: Option<String>,
}

/** Records the source-control state used by the evaluation run. */
#[derive(Serialize)]
struct GitManifest {
    commit: String,
    short_commit: String,
    dirty_worktree: bool,
    dirty_entries: Vec<String>,
}

/** Identifies and verifies one frozen evaluation input set. */
#[derive(Serialize)]
struct InputSetManifest {
    id: String,
    schema_version: u32,
    status: String,
    created_at: String,
    path: String,
    sha256: String,
}

/** Describes the host system on which the evaluation ran. */
#[derive(Serialize)]
struct EnvironmentManifest {
    os: String,
    os_version: String,
    architecture: String,
    cpu: String,
    logical_cpu_count: usize,
    physical_cpu_count: Option<usize>,
    total_memory_bytes: u64,
}

/** Records the immutable identity of one evaluated model. */
#[derive(Serialize)]
struct ModelManifest {
    id: String,
    display_name: String,
    parameter_count: String,
    revision: String,
    sha256: String,
    quantization: String,
    file_name: String,
}

/** Maps an evaluation category to its production prompt version. */
#[derive(Serialize)]
struct PromptManifest {
    category: &'static str,
    version: &'static str,
}

/** Records the sampling policy and deterministic seeds for a run. */
#[derive(Serialize)]
struct SamplingManifest {
    attempts_per_case: u32,
    seed_derivation: &'static str,
    same_seed_across_models: bool,
    seeds: Vec<SeedManifest>,
}

/** Records the deterministic seed assigned to one case attempt. */
#[derive(Serialize)]
struct SeedManifest {
    case_id: String,
    attempt: u32,
    requested_seed: u32,
}

/** Records the compute backends and devices used by one model. */
#[derive(Serialize)]
struct ModelComputeManifest {
    model_id: String,
    backends: BTreeSet<String>,
    devices: BTreeSet<String>,
}

/** Tracks expected, completed and failed evaluation records. */
#[derive(Serialize)]
struct ExecutionManifest {
    case_count: usize,
    model_count: usize,
    expected_record_count: usize,
    records_written: usize,
    completed_count: usize,
    failed_count: usize,
    processing: &'static str,
}

/** Lists the standard files belonging to an evaluation run. */
#[derive(Serialize)]
struct ArtifactManifest {
    raw_results: &'static str,
    raw_results_sha256: Option<String>,
    automatic_scores: &'static str,
    blinded_outputs: &'static str,
    blind_map: &'static str,
    human_ratings: &'static str,
    human_scores: &'static str,
    summary: &'static str,
    statistics: &'static str,
    report: &'static str,
    charts: &'static str,
    derived_artifacts_status: String,
    derived_artifacts_sha256: BTreeMap<String, String>,
}

/** Manages the immutable directory and manifest for one run. */
pub(super) struct RunArtifacts {
    directory: PathBuf,
    manifest_path: PathBuf,
    manifest: RunManifest,
}

impl RunArtifacts {
    /** Creates a new `RunArtifacts` instance for the given evaluation run. */
    pub(super) fn create(
        output_root: &Path,
        cases_path: &Path,
        case_set: &EvaluationCaseSet,
        case_set_sha256: &str,
        fixtures_path: &Path,
        fixture_set: &EvaluationFixtureSet,
        fixture_set_sha256: &str,
        models: &[&ModelDescriptor],
        attempts: u32,
        hardware_acceleration_enabled: bool,
    ) -> Result<Self, String> {
        let started_at = Utc::now();
        let git = git_manifest()?;
        let run_id = format!(
            "{}-{}",
            started_at.format("%Y%m%dT%H%M%SZ"),
            git.short_commit
        );
        let directory = create_unique_run_directory(output_root, &run_id)?;
        fs::create_dir(directory.join(CHARTS_DIRECTORY_PATH)).map_err(|error| {
            format!(
                "failed to create charts directory in '{}': {error}",
                directory.display()
            )
        })?;

        let manifest_path = directory.join(MANIFEST_FILE_NAME);
        let manifest = RunManifest {
            schema_version: 1,
            application_version: env!("CARGO_PKG_VERSION"),
            run_id,
            status: "running".to_string(),
            started_at_utc: rfc3339(started_at),
            completed_at_utc: None,
            date_utc: started_at.format("%Y-%m-%d").to_string(),
            git,
            case_set: InputSetManifest {
                id: case_set.case_set_id.clone(),
                schema_version: case_set.schema_version,
                status: case_set.status.clone(),
                created_at: case_set.created_at.clone(),
                path: cases_path.display().to_string(),
                sha256: case_set_sha256.to_string(),
            },
            fixture_set: InputSetManifest {
                id: fixture_set.fixture_set_id.clone(),
                schema_version: fixture_set.schema_version,
                status: fixture_set.status.clone(),
                created_at: fixture_set.created_at.clone(),
                path: fixtures_path.display().to_string(),
                sha256: fixture_set_sha256.to_string(),
            },
            environment: environment_manifest(),
            hardware_acceleration_enabled,
            runtime: evaluation_runtime_settings(),
            models: models.iter().map(|model| model_manifest(model)).collect(),
            prompt_versions: prompt_versions(),
            sampling: SamplingManifest {
                attempts_per_case: attempts,
                seed_derivation: "SHA-256(\"{case_id}:{attempt}\") first four bytes, little-endian u32",
                same_seed_across_models: true,
                seeds: case_set
                    .cases
                    .iter()
                    .flat_map(|case| {
                        (1..=attempts).map(move |attempt| SeedManifest {
                            case_id: case.id.clone(),
                            attempt,
                            requested_seed: deterministic_seed(&case.id, attempt),
                        })
                    })
                    .collect(),
            },
            cold_warm_run_policy: "Models are evaluated sequentially. One production runtime is created per model; its first request is cold and subsequent requests reuse the loaded model until that model's cases finish.".to_string(),
            compute: models
                .iter()
                .map(|model| ModelComputeManifest {
                    model_id: model.id.to_string(),
                    backends: BTreeSet::new(),
                    devices: BTreeSet::new(),
                })
                .collect(),
            execution: ExecutionManifest {
                case_count: case_set.cases.len(),
                model_count: models.len(),
                expected_record_count: case_set.cases.len() * models.len() * attempts as usize,
                records_written: 0,
                completed_count: 0,
                failed_count: 0,
                processing: "sequential",
            },
            artifacts: ArtifactManifest {
                raw_results: RAW_RESULTS_FILE_NAME,
                raw_results_sha256: None,
                automatic_scores: AUTOMATIC_SCORES_FILE_NAME,
                blinded_outputs: BLINDED_OUTPUTS_FILE_NAME,
                blind_map: BLIND_MAP_FILE_NAME,
                human_ratings: HUMAN_RATINGS_FILE_NAME,
                human_scores: HUMAN_SCORES_FILE_NAME,
                summary: SUMMARY_FILE_NAME,
                statistics: STATISTICS_FILE_NAME,
                report: REPORT_FILE_NAME,
                charts: CHARTS_DIRECTORY_PATH,
                derived_artifacts_status: "pending".to_string(),
                derived_artifacts_sha256: BTreeMap::new(),
            },
            failure: None,
        };
        let artifacts = Self {
            directory,
            manifest_path,
            manifest,
        };
        artifacts.write_manifest(true)?;

        Ok(artifacts)
    }

    /** Returns the directory containing the evaluation run artifacts. */
    pub(super) fn directory(&self) -> &Path {
        &self.directory
    }

    /** Returns the path to the raw results file. */
    pub(super) fn raw_results_path(&self) -> PathBuf {
        self.directory.join(RAW_RESULTS_FILE_NAME)
    }

    /** Records the compute backend and device used for a model. */
    pub(super) fn record_compute(
        &mut self,
        model_id: &str,
        backend: Option<LocalAiComputeBackend>,
        device: Option<&str>,
    ) {
        let Some(compute) = self
            .manifest
            .compute
            .iter_mut()
            .find(|compute| compute.model_id == model_id)
        else {
            return;
        };
        if let Some(backend) = backend {
            compute
                .backends
                .insert(compute_backend_name(backend).to_string());
        }
        if let Some(device) = device.filter(|device| !device.trim().is_empty()) {
            compute.devices.insert(device.to_string());
        }
    }

    /** Records the generated artifacts and their checksums. */
    pub(super) fn record_scoring_artifacts(&mut self, file_names: &[&str]) -> Result<(), String> {
        let checksums = file_names
            .iter()
            .map(|file_name| {
                sha256_file(&self.directory.join(file_name))
                    .map(|checksum| ((*file_name).to_string(), checksum))
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        self.manifest.artifacts.derived_artifacts_status = "scoring_complete".to_string();
        self.manifest.artifacts.derived_artifacts_sha256 = checksums;
        Ok(())
    }

    /** Completes the evaluation run, marking it as completed and recording the final results. */
    pub(super) fn complete(
        &mut self,
        records_written: usize,
        completed_count: usize,
        failed_count: usize,
    ) -> Result<(), String> {
        self.manifest.status = "completed".to_string();
        self.manifest.completed_at_utc = Some(rfc3339(Utc::now()));
        self.manifest.execution.records_written = records_written;
        self.manifest.execution.completed_count = completed_count;
        self.manifest.execution.failed_count = failed_count;
        self.manifest.artifacts.raw_results_sha256 = Some(sha256_file(&self.raw_results_path())?);
        self.write_manifest(false)
    }

    /** Fails the evaluation run, marking it as failed and recording the final results. */
    pub(super) fn fail(
        &mut self,
        records_written: usize,
        completed_count: usize,
        failed_count: usize,
        error: &str,
    ) -> Result<(), String> {
        self.manifest.status = "failed".to_string();
        self.manifest.completed_at_utc = Some(rfc3339(Utc::now()));
        self.manifest.execution.records_written = records_written;
        self.manifest.execution.completed_count = completed_count;
        self.manifest.execution.failed_count = failed_count;
        self.manifest.artifacts.raw_results_sha256 = sha256_file(&self.raw_results_path()).ok();
        self.manifest.failure = Some(error.to_string());
        self.write_manifest(false)
    }

    /**
     * Writes the run manifest to disk.
     * If `create_new` is true, it will create a new file. Otherwise, it will overwrite the existing file.
     */
    fn write_manifest(&self, create_new: bool) -> Result<(), String> {
        let mut content = serde_json::to_vec_pretty(&self.manifest)
            .map_err(|error| format!("failed to serialize run manifest: {error}"))?;
        content.push(b'\n');
        let mut options = OpenOptions::new();
        options.write(true);
        if create_new {
            options.create_new(true);
        } else {
            options.truncate(true);
        }
        let mut file = options.open(&self.manifest_path).map_err(|error| {
            format!(
                "failed to open manifest '{}': {error}",
                self.manifest_path.display()
            )
        })?;
        file.write_all(&content).map_err(|error| {
            format!(
                "failed to write manifest '{}': {error}",
                self.manifest_path.display()
            )
        })?;
        file.sync_all().map_err(|error| {
            format!(
                "failed to synchronize manifest '{}': {error}",
                self.manifest_path.display()
            )
        })
    }
}

/** Generates a deterministic seed based on the case ID and attempt number. */
pub(super) fn deterministic_seed(case_id: &str, attempt: u32) -> u32 {
    let digest = Sha256::digest(format!("{case_id}:{attempt}"));
    u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]])
}

/** Computes the SHA-256 hash of the given byte slice and returns it as a hexadecimal string. */
pub(super) fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/** Computes the SHA-256 hash of the file at the given path and returns it as a hexadecimal string. */
fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("failed to checksum '{}': {error}", path.display()))?;
    Ok(sha256_bytes(&bytes))
}

/**
 * Creates a unique run directory under the given output root for the specified run ID.
 *
 * # Returns
 * The created directory's path on success, or an error on failure.
*/
fn create_unique_run_directory(output_root: &Path, run_id: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(output_root).map_err(|error| {
        format!(
            "failed to create evaluation output root '{}': {error}",
            output_root.display()
        )
    })?;
    let directory = output_root.join(run_id);
    fs::create_dir(&directory).map_err(|error| {
        format!(
            "failed to create immutable run directory '{}': {error}",
            directory.display()
        )
    })?;

    Ok(directory)
}

fn git_manifest() -> Result<GitManifest, String> {
    let commit = git_output(&["rev-parse", "HEAD"])?;
    let short_commit = commit.chars().take(12).collect::<String>();
    let status = git_output(&["status", "--porcelain", "--untracked-files=normal"])?;
    let dirty_entries = status
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();

    Ok(GitManifest {
        commit,
        short_commit,
        dirty_worktree: !dirty_entries.is_empty(),
        dirty_entries,
    })
}

/** Executes a git command with the given arguments and returns its output as a string. */
fn git_output(arguments: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .map_err(|error| format!("failed to execute git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    String::from_utf8(output.stdout)
        .map(|output| output.trim().to_string())
        .map_err(|error| format!("git output was not UTF-8: {error}"))
}

fn environment_manifest() -> EnvironmentManifest {
    let system = System::new_all();
    EnvironmentManifest {
        os: System::name().unwrap_or_else(|| std::env::consts::OS.to_string()),
        os_version: System::long_os_version().unwrap_or_else(|| "unknown".to_string()),
        architecture: std::env::consts::ARCH.to_string(),
        cpu: system
            .cpus()
            .first()
            .map(|cpu| cpu.brand().trim().to_string())
            .filter(|cpu| !cpu.is_empty())
            .unwrap_or_else(|| "unknown".to_string()),
        logical_cpu_count: system.cpus().len(),
        physical_cpu_count: system.physical_core_count(),
        total_memory_bytes: system.total_memory(),
    }
}

fn model_manifest(model: &ModelDescriptor) -> ModelManifest {
    ModelManifest {
        id: model.id.to_string(),
        display_name: model.display_name.to_string(),
        parameter_count: model.parameter_count.to_string(),
        revision: model.source_revision.to_string(),
        sha256: model.sha256.to_string(),
        quantization: model.quantization.to_string(),
        file_name: model.file_name.to_string(),
    }
}

/** Returns the list of all prompt versions currently used in the system. */
fn prompt_versions() -> Vec<PromptManifest> {
    vec![
        PromptManifest {
            category: "tool_routing",
            version: CHAT_TOOL_ROUTER_PROMPT_VERSION_V2,
        },
        PromptManifest {
            category: "query_planning_retrieval",
            version: CHAT_QUERY_PLANNER_PROMPT_VERSION_V2,
        },
        PromptManifest {
            category: "grounded_chat",
            version: CHAT_GROUNDED_PROMPT_VERSION_V2,
        },
        PromptManifest {
            category: "session_analysis_coaching",
            version: ANALYSIS_PROMPT_VERSION,
        },
        PromptManifest {
            category: "training_plan_personalization",
            version: TRAINING_PLAN_PROMPT_VERSION,
        },
    ]
}

fn compute_backend_name(backend: LocalAiComputeBackend) -> &'static str {
    match backend {
        LocalAiComputeBackend::Cpu => "cpu",
        LocalAiComputeBackend::Vulkan => "vulkan",
        LocalAiComputeBackend::Metal => "metal",
    }
}

/** Formats the given `DateTime<Utc>` value as an RFC 3339 string with seconds precision. */
fn rfc3339(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_seed_is_stable_and_varies_by_attempt() {
        assert_eq!(deterministic_seed("grounded-001", 1), 73530241);
        assert_eq!(
            deterministic_seed("grounded-001", 1),
            deterministic_seed("grounded-001", 1)
        );
        assert_ne!(
            deterministic_seed("grounded-001", 1),
            deterministic_seed("grounded-001", 2)
        );
    }

    #[test]
    fn run_directories_are_created_once_and_never_reused() {
        let temporary = tempfile::tempdir().unwrap();
        let created =
            create_unique_run_directory(temporary.path(), "20261118T120000Z-abc123").unwrap();
        assert!(created.is_dir());
        let error =
            create_unique_run_directory(temporary.path(), "20261118T120000Z-abc123").unwrap_err();
        assert!(error.contains("immutable run directory"));
    }

    #[test]
    fn input_checksums_are_stable() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("input.json");
        fs::write(&path, b"frozen-input").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "23b57499cad5e8dd735d7260115bacbd89e8e0fcdb5d548c966f098c707e9040"
        );
    }

    #[test]
    fn manifest_records_and_finalizes_reproducibility_metadata() {
        let temporary = tempfile::tempdir().unwrap();
        let evaluation_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evaluation");
        let cases_path = evaluation_root.join("cases/final-v1.json");
        let fixtures_path = evaluation_root.join("fixtures/synthetic-v1.json");
        let case_set: EvaluationCaseSet =
            serde_json::from_str(&fs::read_to_string(&cases_path).unwrap()).unwrap();
        let fixture_set: EvaluationFixtureSet =
            serde_json::from_str(&fs::read_to_string(&fixtures_path).unwrap()).unwrap();
        let case_set_sha256 = sha256_file(&cases_path).unwrap();
        let fixture_set_sha256 = sha256_file(&fixtures_path).unwrap();
        let model = crate::local_model::model_by_id("qwen3.5-2b-q4-k-m").unwrap();

        let mut artifacts = RunArtifacts::create(
            temporary.path(),
            &cases_path,
            &case_set,
            &case_set_sha256,
            &fixtures_path,
            &fixture_set,
            &fixture_set_sha256,
            &[model],
            1,
            true,
        )
        .unwrap();
        artifacts.record_compute(
            model.id,
            Some(LocalAiComputeBackend::Cpu),
            Some("test-device"),
        );
        fs::write(artifacts.raw_results_path(), b"{}\n").unwrap();
        let scoring_files = [
            AUTOMATIC_SCORES_FILE_NAME,
            BLINDED_OUTPUTS_FILE_NAME,
            BLIND_MAP_FILE_NAME,
            HUMAN_RATINGS_FILE_NAME,
            SUMMARY_FILE_NAME,
        ];
        for &file_name in &scoring_files {
            fs::write(artifacts.directory().join(file_name), b"test\n").unwrap();
        }
        artifacts.record_scoring_artifacts(&scoring_files).unwrap();
        artifacts.complete(100, 100, 0).unwrap();

        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(&artifacts.manifest_path).unwrap()).unwrap();
        assert_eq!(manifest["status"], "completed");
        assert_eq!(manifest["execution"]["expected_record_count"], 100);
        assert_eq!(manifest["execution"]["records_written"], 100);
        assert!(manifest["artifacts"]["raw_results_sha256"]
            .as_str()
            .is_some_and(|checksum| checksum.len() == 64));
        assert_eq!(
            manifest["artifacts"]["derived_artifacts_status"],
            "scoring_complete"
        );
        assert_eq!(
            manifest["artifacts"]["derived_artifacts_sha256"]
                .as_object()
                .unwrap()
                .len(),
            scoring_files.len()
        );
        assert_eq!(manifest["compute"][0]["backends"][0], "cpu");
        assert_eq!(manifest["compute"][0]["devices"][0], "test-device");
        assert_eq!(manifest["sampling"]["seeds"].as_array().unwrap().len(), 100);
        assert_eq!(manifest["runtime"]["llama_cpp_binding_version"], "0.1.160");
        assert!(artifacts.directory.join(CHARTS_DIRECTORY_PATH).is_dir());
    }
}
