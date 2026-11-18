use std::{
    collections::HashMap,
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
        Arc, Mutex, MutexGuard,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use chrono::Utc;
use llama_cpp_2::{
    context::params::LlamaContextParams,
    json_schema_to_grammar, list_llama_ggml_backend_devices,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaModel},
    sampling::LlamaSampler,
    LlamaBackendDevice, LlamaBackendDeviceType,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{mpsc as tokio_mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::local_model::{
    installed_selected_model_identity, selected_model_runtime_state, ModelProvenance,
    SelectedModelIdentity,
};

// the unused version 1 prompts would produce dead code warnings, kept for reference
#[allow(dead_code)]
pub(crate) mod prompts;
use prompts::{
    build_health_check_request_v1, CHAT_QUERY_PLANNER_PROMPT_VERSION_V2,
    CHAT_TOOL_ROUTER_PROMPT_VERSION_V2,
};

/**
 * How many requests are allowed to be queued for processing,
 * apart from the currently active request.
 */
const REQUEST_QUEUE_CAPACITY: usize = 8;
/** The maximum token context available to one request. */
const CONTEXT_SIZE: u32 = 8192;
/** The number of tokens llama.cpp can process in one batch. */
const BATCH_SIZE: u32 = 512;
/** The maximum response length in tokens. */
const MAX_OUTPUT_TOKENS: u32 = 2048;
/** The number of tokens to use for the health check request. */
const HEALTH_CHECK_OUTPUT_TOKENS: u32 = 16;
/** The duration of inactivity after which the model will be unloaded. */
const IDLE_UNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/** The timeout for the health check request. */
const HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(2 * 60);

/** The pinned llama.cpp Rust binding version used by the production runtime. */
#[cfg(feature = "thesis-eval")]
const LLAMA_CPP_BINDING_VERSION: &str = "0.1.160";
/** The number of recent tokens considered for repetition penalties. */
const SAMPLING_PENALTY_LAST_N: i32 = 64;
/** The multiplier applied to repeated tokens. */
const SAMPLING_REPEAT_PENALTY: f32 = 1.0;
/** The penalty applied according to token frequency. */
const SAMPLING_FREQUENCY_PENALTY: f32 = 0.0;
/** The penalty applied when a token is already present. */
const SAMPLING_PRESENCE_PENALTY: f32 = 1.5;
/** The maximum number of candidate tokens retained by top-k sampling. */
const SAMPLING_TOP_K: i32 = 20;
/** The minimum number of candidate tokens retained by top-p sampling. */
const SAMPLING_MINIMUM_KEEP: usize = 1;
/** The sampling temperature used for non-thinking requests. */
const NON_THINKING_TEMPERATURE: f32 = 0.7;
/** The cumulative probability threshold for non-thinking requests. */
const NON_THINKING_TOP_P: f32 = 0.8;
/** The sampling temperature used for thinking requests. */
const THINKING_TEMPERATURE: f32 = 1.0;
/** The cumulative probability threshold for thinking requests. */
const THINKING_TOP_P: f32 = 0.95;
/**
 * The Tauri event name emitted whenever runtime information changes,
 * e.g. when the model is loaded, unloaded, or encounters an error.
 */
const RUNTIME_STATUS_EVENT: &str = "local_ai_runtime_status_changed";

#[derive(Debug, Clone, Copy)]
struct LocalAiRuntimeConfig {
    request_queue_capacity: usize,
    idle_unload_timeout: Duration,
}

impl Default for LocalAiRuntimeConfig {
    fn default() -> Self {
        Self {
            request_queue_capacity: REQUEST_QUEUE_CAPACITY,
            idle_unload_timeout: IDLE_UNLOAD_TIMEOUT,
        }
    }
}

/** Returns the production runtime and sampling settings recorded by thesis runs. */
#[cfg(feature = "thesis-eval")]
pub(crate) fn evaluation_runtime_settings() -> Value {
    serde_json::json!({
        "context_size_tokens": CONTEXT_SIZE,
        "batch_size_tokens": BATCH_SIZE,
        "request_queue_capacity": REQUEST_QUEUE_CAPACITY,
        "idle_unload_timeout_seconds": IDLE_UNLOAD_TIMEOUT.as_secs(),
        "llama_cpp_binding_version": LLAMA_CPP_BINDING_VERSION,
        "sampling": {
            "grammar_constrained_greedy_prompt_versions": [
                CHAT_TOOL_ROUTER_PROMPT_VERSION_V2,
                CHAT_QUERY_PLANNER_PROMPT_VERSION_V2
            ],
            "penalty_last_n": SAMPLING_PENALTY_LAST_N,
            "repeat_penalty": SAMPLING_REPEAT_PENALTY,
            "frequency_penalty": SAMPLING_FREQUENCY_PENALTY,
            "presence_penalty": SAMPLING_PRESENCE_PENALTY,
            "top_k": SAMPLING_TOP_K,
            "minimum_tokens_to_keep": SAMPLING_MINIMUM_KEEP,
            "non_thinking_temperature": NON_THINKING_TEMPERATURE,
            "non_thinking_top_p": NON_THINKING_TOP_P,
            "thinking_temperature": THINKING_TEMPERATURE,
            "thinking_top_p": THINKING_TOP_P
        }
    })
}

/**
 * Represents the current status of the local AI runtime.
 *
 * # Variants
 * - `Unavailable`: The local AI runtime is not available.
 * - `Unloaded`: The model is not loaded.
 * - `Loading`: The model is currently being loaded.
 * - `Ready`: The model is loaded and ready to process requests.
 * - `Generating`: The model is currently generating a response.
 * - `Unloading`: The model is being unloaded.
 * - `Error`: The runtime encountered an error.
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalAiRuntimeStatus {
    Unavailable,
    Unloaded,
    Loading,
    Ready,
    Generating,
    Unloading,
    Error,
}

/**
 * Identifies the compute backend used by the currently loaded local AI model.
 *
 * # Variants
 * - `Cpu`: The model is running on the CPU.
 * - `Vulkan`: The model is running on the Vulkan backend.
 * - `Metal`: The model is running on the Metal backend.
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalAiComputeBackend {
    Cpu,
    Vulkan,
    Metal,
}

impl LocalAiComputeBackend {
    fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Vulkan => "vulkan",
            Self::Metal => "metal",
        }
    }
}

/** Represents an error encountered by the local AI engine. */
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiEngineError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl AiEngineError {
    /**
     * Creates a new `AiEngineError` instance with the specified code, message and retryable flag.
     */
    pub(crate) fn new(code: &str, message: &str, retryable: bool) -> Self {
        Self {
            code: code.to_string(),
            message: message.to_string(),
            retryable,
        }
    }

    /**
     * Creates a new `AiEngineError` indicating that the local AI model is not installed.
     */
    fn model_not_installed() -> Self {
        Self::new(
            "model_not_installed",
            "The local AI model is not installed.",
            false,
        )
    }

    /**
     * Creates a new `AiEngineError` indicating that the local AI model failed to load.
     */
    fn model_load_failed() -> Self {
        Self::new(
            "model_load_failed",
            "The local AI model could not be loaded.",
            true,
        )
    }

    /**
     * Creates a new `AiEngineError` indicating that the local AI request was cancelled.
     */
    fn request_cancelled() -> Self {
        Self::new("cancelled", "The local AI request was cancelled.", true)
    }

    /**
     * Creates a new `AiEngineError` indicating that the generation failed with the specified message.
     */
    fn generation_failed(message: &str) -> Self {
        Self::new("generation_failed", message, true)
    }

    /**
     * Creates a new `AiEngineError` indicating that the local AI runtime is unavailable.
     */
    fn engine_unavailable() -> Self {
        Self::new(
            "engine_unavailable",
            "The local AI runtime is not available.",
            true,
        )
    }
}

impl std::fmt::Display for AiEngineError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for AiEngineError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAiRuntimeInfo {
    pub status: LocalAiRuntimeStatus,
    pub model_id: String,
    pub model_revision: String,
    pub active_request_id: Option<String>,
    pub queued_request_count: usize,
    pub loaded_at: Option<String>,
    pub last_used_at: Option<String>,
    pub hardware_acceleration_enabled: bool,
    pub compute_backend: Option<LocalAiComputeBackend>,
    pub compute_device: Option<String>,
    pub error: Option<AiEngineError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAiHealthCheckResult {
    pub runtime_info: LocalAiRuntimeInfo,
    pub total_duration_ms: u64,
    pub load_duration_ms: u64,
    pub prompt_evaluation_duration_ms: u64,
    pub generation_duration_ms: u64,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub tokens_per_second: f64,
    pub compute_backend: LocalAiComputeBackend,
    pub compute_device: Option<String>,
    pub sampling_seed: Option<u32>,
    pub cold_start: bool,
}

/**
 * Represents the purpose of an AI generation request.
 *
 * # Variants
 * - `HealthCheck`: The request is for a health check.
 * - `Chat`: The request is for a chat interaction.
 * - `Analysis`: The request is for improving analysis results.
 * - `TrainingPlan`: The request is for generating a training plan.
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum AiPurpose {
    HealthCheck,
    Chat,
    Analysis,
    TrainingPlan,
}

impl AiPurpose {
    fn as_str(self) -> &'static str {
        match self {
            Self::HealthCheck => "health_check",
            Self::Chat => "chat",
            Self::Analysis => "analysis",
            Self::TrainingPlan => "training_plan",
        }
    }
}

/**
 * Represents the role of a participant in an AI generation request.
 *
 * # Variants
 * - `System`: Provides instructions or context for the model.
 * - `User`: The user's question or input.
 * - `Assistant`: Represents text the model previously generated.
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum AiRole {
    System,
    User,
    Assistant,
}

impl AiRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct AiMessage {
    pub role: AiRole,
    pub content: String,
}

/**
 * Represents the reasoning mode of an AI generation request.
 *
 * # Variants
 * - `Thinking`: The model is expected to perform reasoning.
 * - `NonThinking`: The model is not expected to perform reasoning.
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AiReasoningMode {
    Thinking,
    NonThinking,
}

impl AiReasoningMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Thinking => "thinking",
            Self::NonThinking => "non_thinking",
        }
    }
}

#[derive(Debug, Clone)]
/**
 * Represents the response format of an AI generation request.
 *
 * # Variants
 * - `Text`: The response is plain text.
 * - `JsonSchema`: The response should be formatted according to a JSON schema.
 */
#[allow(dead_code)]
pub(crate) enum AiResponseFormat {
    Text,
    JsonSchema { schema: String },
}

/**
 * Represents a request for AI generation.
 *
 * The fields are intentionally private so feature modules use
 * the versioned prompt builders instead of directly constructing requests.
 */
#[derive(Debug, Clone)]
pub(crate) struct AiGenerationRequest {
    request_id: String,
    #[allow(dead_code)]
    contract: AiPromptContract,
    execution: Option<AiExecutionContext>,
    messages: Vec<AiMessage>,
    reasoning_mode: AiReasoningMode,
    response_format: AiResponseFormat,
    maximum_output_tokens: u32,
}

/** Binds a generation request to one immutable model selection and sampling seed. */
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AiExecutionContext {
    pub expected_model: ModelProvenance,
    pub sampling_seed: Option<u32>,
}

impl AiGenerationRequest {
    /** Returns the configured output-token limit for evaluation measurements. */
    #[cfg(feature = "thesis-eval")]
    pub(crate) fn maximum_output_tokens(&self) -> u32 {
        self.maximum_output_tokens
    }

    pub(crate) fn bind(
        mut self,
        expected_model: ModelProvenance,
        sampling_seed: Option<u32>,
    ) -> Self {
        self.execution = Some(AiExecutionContext {
            expected_model,
            sampling_seed,
        });
        self
    }
}

/** Identifies the purpose and version of a prompt contract. */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AiPromptContract {
    purpose: AiPurpose,
    version: &'static str,
}

#[derive(Debug, Clone)]
pub(crate) struct AiGenerationResult {
    pub text: String,
    pub model_provenance: ModelProvenance,
    pub prompt_version: String,
    pub reasoning_mode: AiReasoningMode,
    pub sampling_seed: Option<u32>,
    pub total_duration_ms: u64,
    pub load_duration_ms: u64,
    pub prompt_evaluation_duration_ms: u64,
    pub generation_duration_ms: u64,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub tokens_per_second: f64,
    pub compute_backend: LocalAiComputeBackend,
    pub compute_device: Option<String>,
    pub cold_start: bool,
}

type ModelIdentityResolver =
    Arc<dyn Fn() -> Result<SelectedModelIdentity, AiEngineError> + Send + Sync>;
type RuntimeStatusEmitter = Arc<dyn Fn(&LocalAiRuntimeInfo) + Send + Sync>;
type InferenceBackendFactory =
    Box<dyn FnOnce(bool) -> Result<Box<dyn InferenceBackend>, AiEngineError> + Send>;

/**
 * Represents the interface for an AI inference backend.
 *
 * Implementors of this trait are responsible for loading models, generating responses,
 * and unloading models.
 */
trait InferenceBackend: Send {
    fn is_model_loaded(&self) -> bool;

    fn load_model(&mut self, model_path: &Path) -> Result<(), AiEngineError>;

    fn generate(
        &mut self,
        request: &AiGenerationRequest,
        cancellation: &CancellationToken,
        event_sender: &tokio_mpsc::UnboundedSender<AiGenerationEvent>,
    ) -> Result<AiGenerationResult, AiEngineError>;

    fn unload_model(&mut self);

    // uses the CPU backend by default if no other accelerator is available
    fn compute_selection(&self) -> (LocalAiComputeBackend, Option<String>) {
        (LocalAiComputeBackend::Cpu, None)
    }
}

#[derive(Debug, Clone)]
struct BackendModulePaths {
    cpu: PathBuf,
    vulkan: PathBuf,
}

impl BackendModulePaths {
    /** Resolves the paths to the backend modules for the current environment. */
    fn resolve(app_handle: &AppHandle) -> Self {
        let development_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("local-ai-native")
            .join("backends");
        let packaged_root = app_handle
            .path()
            .resource_dir()
            .ok()
            .map(|path| path.join("local-ai-backends"));
        let root = packaged_root
            .filter(|path| path.join("cpu").is_dir())
            .unwrap_or(development_root);

        Self {
            cpu: root.join("cpu"),
            vulkan: root.join("vulkan"),
        }
    }
}

/** Represents the selection of an accelerator device for local AI computation. */
#[derive(Debug, Clone, PartialEq, Eq)]
struct AcceleratorSelection {
    backend: LocalAiComputeBackend,
    device_index: usize,
    device_name: String,
}

type ModelLoadFallbackResult<T> =
    Result<(T, Option<AcceleratorSelection>, Option<String>), (Option<String>, String)>;

/**
 * Attempts to load a model with the specified accelerator, falling back to the CPU if necessary.
 *
 * # Returns
 * A tuple containing the loaded model, the selected accelerator (if any) and
 * an optional error message from the accelerator attempt,
 * or a tuple containing the accelerator error (if any) and the CPU error if the fallback also fails.
*/
fn load_model_with_cpu_fallback<T>(
    accelerator: Option<&AcceleratorSelection>,
    mut load: impl FnMut(Option<&AcceleratorSelection>) -> Result<T, String>,
    mut probe: impl FnMut(&T) -> Result<(), String>,
) -> ModelLoadFallbackResult<T> {
    let mut acceleration_error = None;

    // try to load the model with the specified accelerator
    if let Some(accelerator) = accelerator {
        match load(Some(accelerator)).and_then(|model| {
            probe(&model)?;
            Ok(model)
        }) {
            Ok(model) => return Ok((model, Some(accelerator.clone()), None)),
            Err(error) => acceleration_error = Some(error),
        }
    }

    // if the accelerator failed or was not specified, fall back to CPU
    load(None)
        .map(|model| (model, None, acceleration_error.clone()))
        .map_err(|cpu_error| (acceleration_error, cpu_error))
}

/**
 * Returns the number of GPU layers available for the local AI runtime.
 *
 * # Returns
 * * If the accelerator is specified, returns the largest number which can be represented
 * by a `u32`. This does not mean that the model will have that many GPU layers, it only
 * indicates full GPU offload.
 * * If the accelerator is not specified, returns 0.
 */
fn gpu_layer_count(accelerator: Option<&AcceleratorSelection>) -> u32 {
    if accelerator.is_some() {
        u32::MAX
    } else {
        0
    }
}

/** Represents the backend implementation for the Llama.cpp inference engine. */
struct LlamaCppBackend {
    backend: LlamaBackend,
    model: Option<LlamaModel>,
    hardware_acceleration_enabled: bool,
    compute_backend: LocalAiComputeBackend,
    compute_device: Option<String>,
}

impl LlamaCppBackend {
    /**
     * Creates a new `LlamaCppBackend` instance with the specified hardware acceleration setting
     * and module paths.
     *
     * # Arguments
     * * `hardware_acceleration_enabled` - Whether hardware acceleration should be enabled or not.
     * * `module_paths` - The paths to the backend modules.
     *
     * # Returns
     * The default CPU settings if the backend was successfully initialized,
     * or an error if the backend could not be initialized.
     */
    fn new(
        hardware_acceleration_enabled: bool,
        module_paths: BackendModulePaths,
    ) -> Result<Self, AiEngineError> {
        // Route native llama.cpp and GGML output through the application logger before loading
        // any dynamic backend. The logging filter suppresses verbose model metadata and layer
        // allocation messages while retaining native errors.
        llama_cpp_2::send_logs_to_tracing(llama_cpp_2::LogOptions::default());

        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            if !directory_contains_dynamic_library(&module_paths.cpu) {
                tracing::error!(
                    "The required llama.cpp CPU backend was not found at '{}'.",
                    module_paths.cpu.display()
                );
                return Err(AiEngineError::model_load_failed());
            }
            llama_cpp_2::llama_backend::load_backends_from_path(&module_paths.cpu);

            if hardware_acceleration_enabled {
                if directory_contains_dynamic_library(&module_paths.vulkan) {
                    llama_cpp_2::llama_backend::load_backends_from_path(&module_paths.vulkan);
                } else {
                    tracing::warn!(
                        "The optional llama.cpp Vulkan backend was not found at '{}'; using CPU inference.",
                        module_paths.vulkan.display()
                    );
                }
            }
        }

        // on macOS, we currently do not load any dynamic libraries explicitly
        #[cfg(target_os = "macos")]
        let _ = module_paths;

        let backend = LlamaBackend::init().map_err(|error| {
            tracing::error!(
                error = %error,
                "Failed to initialize llama.cpp"
            );
            AiEngineError::model_load_failed()
        })?;

        Ok(Self {
            backend,
            model: None,
            hardware_acceleration_enabled,
            compute_backend: LocalAiComputeBackend::Cpu,
            compute_device: None,
        })
    }

    /**
     * Loads a model with the specified accelerator selection.
     *
     * # Arguments
     * * `model_path` - The path to the model file.
     * * `accelerator` - An optional reference to the selected accelerator.
     *
     * # Returns
     * The `LlamaModel` instance if the model was successfully loaded,
     * or an error message if the accelerator could not be used or the model could not be loaded.
     */
    fn load_model_with_selection(
        &self,
        model_path: &Path,
        accelerator: Option<&AcceleratorSelection>,
    ) -> Result<LlamaModel, String> {
        let mut params = LlamaModelParams::default()
            .with_n_gpu_layers(gpu_layer_count(accelerator))
            .with_use_mmap(true)
            .with_use_mlock(false);

        if let Some(accelerator) = accelerator {
            params = params
                .with_devices(&[accelerator.device_index])
                .map_err(|e| format!("failed to select the GPU device: {e}"))?;
        }

        LlamaModel::load_from_file(&self.backend, model_path, &params)
            .map_err(|e| format!("failed to load the model: {e}"))
    }

    /** Verifies that the GPU-loaded model can allocate a production-sized inference context. */
    fn probe_gpu_context(&self, model: &LlamaModel) -> Result<(), String> {
        model
            .new_context(&self.backend, inference_context_params())
            .map(drop)
            .map_err(|e| format!("failed to allocate the GPU context: {e}"))
    }
}

impl InferenceBackend for LlamaCppBackend {
    fn is_model_loaded(&self) -> bool {
        self.model.is_some()
    }

    /**
     * Loads a model from the specified path, attempting GPU acceleration if available.
     *
     * # Returns
     * `Ok(())` if the model was successfully loaded, or an error otherwise.
     */
    fn load_model(&mut self, model_path: &Path) -> Result<(), AiEngineError> {
        let accelerator = if self.hardware_acceleration_enabled
            && self.backend.supports_gpu_offload()
        {
            let devices = list_llama_ggml_backend_devices();
            for device in &devices {
                tracing::info!(
                    "Detected local AI device {}: backend={}, type={:?}, description={}, free_memory={}, total_memory={}",
                    device.index,
                    device.backend,
                    device.device_type,
                    device.description,
                    device.memory_free,
                    device.memory_total
                );
            }
            select_accelerator(&devices)
        } else {
            None
        };

        if let Some(accelerator) = &accelerator {
            tracing::info!(
                "Attempting full local AI offload using {:?}: {}",
                accelerator.backend,
                accelerator.device_name
            );
        } else if self.hardware_acceleration_enabled {
            tracing::info!(
                "No compatible GPU backend was detected for local AI. Using CPU inference."
            );
        }

        match load_model_with_cpu_fallback(
            accelerator.as_ref(),
            |selection| self.load_model_with_selection(model_path, selection),
            |model| self.probe_gpu_context(model),
        ) {
            Ok((model, selected_accelerator, fallback_reason)) => {
                if let Some(reason) = fallback_reason {
                    tracing::warn!(
                        "Local AI hardware acceleration could not be initialized ({reason}). Falling back to CPU inference."
                    );
                }
                self.model = Some(model);
                if let Some(selected) = selected_accelerator {
                    self.compute_backend = selected.backend;
                    self.compute_device = Some(selected.device_name);
                } else {
                    self.compute_backend = LocalAiComputeBackend::Cpu;
                    self.compute_device = None;
                }
            }
            Err((acceleration_error, cpu_error)) => {
                if let Some(reason) = acceleration_error {
                    tracing::warn!(
                        reason = %reason,
                        "Local AI hardware acceleration could not be initialized"
                    );
                }
                tracing::error!(
                    error = %cpu_error,
                    "Failed to load the local AI model on CPU"
                );
                return Err(AiEngineError::model_load_failed());
            }
        }

        Ok(())
    }

    fn generate(
        &mut self,
        request: &AiGenerationRequest,
        cancellation: &CancellationToken,
        event_sender: &tokio_mpsc::UnboundedSender<AiGenerationEvent>,
    ) -> Result<AiGenerationResult, AiEngineError> {
        generate(
            &self.backend,
            self.model
                .as_ref()
                .expect("the runtime only generates after loading the model"),
            request,
            cancellation,
            event_sender,
        )
    }

    fn unload_model(&mut self) {
        self.model = None;
    }

    fn compute_selection(&self) -> (LocalAiComputeBackend, Option<String>) {
        (self.compute_backend, self.compute_device.clone())
    }
}

/**
 * Checks if the specified directory contains any dynamic library files,
 * e.g. `.dll` on Windows or `.so` on Linux.
 */
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn directory_contains_dynamic_library(path: &Path) -> bool {
    std::fs::read_dir(path)
        .map(|entries| {
            entries.flatten().any(|entry| {
                let file_name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                entry.path().is_file()
                    && (file_name.ends_with(".dll")
                        || file_name.ends_with(".so")
                        || file_name.contains(".so."))
            })
        })
        .unwrap_or(false)
}

/**
 * Selects the most suitable accelerator from the list of available devices.
 *
 * # Arguments
 * * `devices` - A slice of available Llama backend devices.
 *
 * # Returns
 * An `AcceleratorSelection` instance if a suitable accelerator is found, or
 * `None` if no suitable accelerator is available.
 */
fn select_accelerator(devices: &[LlamaBackendDevice]) -> Option<AcceleratorSelection> {
    devices
        .iter()
        .filter_map(|device| {
            let backend = compute_backend_for_device(device)?;
            let priority = match device.device_type {
                LlamaBackendDeviceType::Gpu => 2_u8,
                LlamaBackendDeviceType::IntegratedGpu => 1_u8,
                _ => return None,
            };
            Some((device, backend, priority))
        })
        .max_by(|(left, _, left_priority), (right, _, right_priority)| {
            left_priority
                .cmp(right_priority)
                .then_with(|| left.memory_free.cmp(&right.memory_free))
                .then_with(|| right.index.cmp(&left.index))
        })
        .map(|(device, backend, _)| AcceleratorSelection {
            backend,
            device_index: device.index,
            device_name: if device.description.trim().is_empty() {
                device.name.clone()
            } else {
                device.description.clone()
            },
        })
}

/**
 * Returns the corresponding compute backend for the given device,
 * or `None` if there is no suitable backend.
 */
fn compute_backend_for_device(device: &LlamaBackendDevice) -> Option<LocalAiComputeBackend> {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    if device.backend.eq_ignore_ascii_case("vulkan") {
        return Some(LocalAiComputeBackend::Vulkan);
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if device.backend.eq_ignore_ascii_case("metal") {
        return Some(LocalAiComputeBackend::Metal);
    }

    None
}

/**
 * Represents the different events that can occur during the lifecycle of an AI generation request.
 *
 * # Variants
 * - `Queued`: The request has been accepted and placed in the queue for processing.
 * - `Loading`: The model is loading. If the model is already loaded, this is skipped.
 * - `Started`: The model is ready and generation has started.
 * - `TextDelta`: Partial text has been generated.
 * - `Completed`: The generation has completed successfully.
 * - `Cancelled`: The generation was cancelled.
 * - `Error`: An error occurred during generation.
 */
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) enum AiGenerationEvent {
    Queued {
        request_id: String,
    },
    Loading {
        request_id: String,
    },
    Started {
        request_id: String,
    },
    TextDelta {
        request_id: String,
        text: String,
    },
    Completed {
        request_id: String,
        result: AiGenerationResult,
    },
    Cancelled {
        request_id: String,
    },
    Error {
        request_id: String,
        error: AiEngineError,
    },
}

struct QueuedRequest {
    request: AiGenerationRequest,
    model_provenance: ModelProvenance,
    accepted_at: Instant,
    cancellation: CancellationToken,
    event_sender: tokio_mpsc::UnboundedSender<AiGenerationEvent>,
    result_sender: oneshot::Sender<Result<AiGenerationResult, AiEngineError>>,
}

/** Measurements that are available even when a request does not complete successfully. */
#[derive(Default)]
struct AiRequestAttemptMetrics {
    load_duration_ms: Option<u64>,
    compute_backend: Option<LocalAiComputeBackend>,
    compute_device: Option<String>,
    cold_start: Option<bool>,
}

/**
 * Represents messages sent to the worker thread.
 *
 * # Variants
 * - `Generate`: Requests the worker to generate a response for a queued request.
 * - `Unload`: Requests the worker to unload the model.
 * - `Shutdown`: Requests the worker to shut down.
 */
enum WorkerMessage {
    Generate(QueuedRequest),
    Unload {
        acknowledgement: oneshot::Sender<Result<(), AiEngineError>>,
    },
    Shutdown,
}

/**
 * Represents the shared state of the local AI runtime.
 *
 * This struct holds runtime information, cancellation tokens, host callbacks
 * and flags for request acceptance and model availability.
 */
struct RuntimeShared {
    info: Mutex<LocalAiRuntimeInfo>,
    current_model: Mutex<ModelProvenance>,
    cancellations: Mutex<HashMap<String, CancellationToken>>,
    submission_gate: Mutex<()>,
    accepting_requests: AtomicBool,
    model_available: AtomicBool,
    runtime_started: AtomicBool,
    hardware_acceleration_enabled: AtomicBool,
    model_identity_resolver: ModelIdentityResolver,
    status_emitter: RuntimeStatusEmitter,
}

impl RuntimeShared {
    /** Returns a snapshot of the current runtime information. */
    fn snapshot(&self) -> LocalAiRuntimeInfo {
        lock_unpoisoned(&self.info).clone()
    }

    /** Updates the runtime information and returns the updated snapshot. */
    fn update(&self, update: impl FnOnce(&mut LocalAiRuntimeInfo)) -> LocalAiRuntimeInfo {
        let snapshot = {
            let mut info = lock_unpoisoned(&self.info);
            update(&mut info);
            info.clone()
        };
        (self.status_emitter)(&snapshot);

        snapshot
    }
}

pub struct LocalAiState {
    sender: SyncSender<WorkerMessage>,
    shared: Arc<RuntimeShared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl LocalAiState {
    /** Creates a new instance of the local AI state with the given application handle.
     *
     * # Returns
     * The created `LocalAiState` instance, or an error if the worker thread could not be started.
     */
    pub fn new(app_handle: AppHandle) -> Result<Self, String> {
        let (initial_selected_model, _) =
            selected_model_runtime_state(&app_handle).map_err(|error| error.message)?;
        let model_identity_app_handle = app_handle.clone();
        let model_identity_resolver: ModelIdentityResolver = Arc::new(move || {
            installed_selected_model_identity(&model_identity_app_handle)
                .map_err(|_| AiEngineError::model_not_installed())
        });
        let module_paths = BackendModulePaths::resolve(&app_handle);
        let status_emitter: RuntimeStatusEmitter = Arc::new(move |snapshot| {
            let _ = app_handle.emit(RUNTIME_STATUS_EVENT, snapshot.clone());
        });
        let backend_factory: InferenceBackendFactory =
            Box::new(move |hardware_acceleration_enabled| {
                LlamaCppBackend::new(hardware_acceleration_enabled, module_paths)
                    .map(|backend| Box::new(backend) as Box<dyn InferenceBackend>)
            });

        Self::new_with_dependencies_for_model(
            model_identity_resolver,
            status_emitter,
            backend_factory,
            LocalAiRuntimeConfig::default(),
            initial_selected_model.provenance(),
        )
    }

    /** Creates the production runtime around one explicit model for the thesis evaluator. */
    #[cfg(feature = "thesis-eval")]
    pub(crate) fn new_for_evaluation(
        identity: SelectedModelIdentity,
        hardware_acceleration_enabled: bool,
    ) -> Result<Self, String> {
        let initial_provenance = identity.provenance();
        let model_identity_resolver: ModelIdentityResolver = Arc::new(move || Ok(identity.clone()));
        let backend_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("local-ai-native")
            .join("backends");
        let module_paths = BackendModulePaths {
            cpu: backend_root.join("cpu"),
            vulkan: backend_root.join("vulkan"),
        };
        let backend_factory: InferenceBackendFactory = Box::new(move |enabled| {
            LlamaCppBackend::new(enabled, module_paths)
                .map(|backend| Box::new(backend) as Box<dyn InferenceBackend>)
        });
        let state = Self::new_with_dependencies_for_model(
            model_identity_resolver,
            Arc::new(|_| {}),
            backend_factory,
            LocalAiRuntimeConfig::default(),
            initial_provenance,
        )?;
        if !hardware_acceleration_enabled {
            state
                .configure_hardware_acceleration(false)
                .map_err(|error| error.message)?;
        }

        Ok(state)
    }

    /** Creates a new instance of the local AI state with the specified dependencies.
     *
     * # Parameters
     * - `model_identity_resolver`: A resolver for the selected installed model identity.
     * - `status_emitter`: A callback for emitting runtime status updates.
     * - `backend_factory`: A factory for creating the inference backend.
     * - `config`: The runtime configuration for the local AI.
     * - `initial_model_identity`: The identity of the initial LLM to use.
     *
     * # Returns
     * The created `LocalAiState` instance, or an error if the worker thread could not be started.
     */
    fn new_with_dependencies_for_model(
        model_identity_resolver: ModelIdentityResolver,
        status_emitter: RuntimeStatusEmitter,
        backend_factory: InferenceBackendFactory,
        config: LocalAiRuntimeConfig,
        initial_model_provenance: ModelProvenance,
    ) -> Result<Self, String> {
        let model_available = model_identity_resolver().is_ok();
        let shared = Arc::new(RuntimeShared {
            info: Mutex::new(LocalAiRuntimeInfo {
                status: if model_available {
                    LocalAiRuntimeStatus::Unloaded
                } else {
                    LocalAiRuntimeStatus::Unavailable
                },
                model_id: initial_model_provenance.model_id.clone(),
                model_revision: initial_model_provenance.model_revision.clone(),
                active_request_id: None,
                queued_request_count: 0,
                loaded_at: None,
                last_used_at: None,
                hardware_acceleration_enabled: true,
                compute_backend: None,
                compute_device: None,
                error: None,
            }),
            current_model: Mutex::new(initial_model_provenance),
            cancellations: Mutex::new(HashMap::new()),
            submission_gate: Mutex::new(()),
            accepting_requests: AtomicBool::new(true),
            model_available: AtomicBool::new(model_available),
            runtime_started: AtomicBool::new(false),
            hardware_acceleration_enabled: AtomicBool::new(true),
            model_identity_resolver,
            status_emitter,
        });

        let (sender, receiver) = bounded_request_queue(config.request_queue_capacity);
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("local-ai-worker".to_string())
            .spawn(move || {
                run_worker(
                    receiver,
                    worker_shared,
                    backend_factory,
                    config.idle_unload_timeout,
                )
            })
            .map_err(|e| format!("Failed to start the local AI worker: {e}"))?;

        Ok(Self {
            sender,
            shared,
            worker: Mutex::new(Some(worker)),
        })
    }

    /** Returns a snapshot of the current runtime information. */
    pub(crate) fn runtime_info(&self) -> LocalAiRuntimeInfo {
        self.shared.snapshot()
    }

    /** Returns the immutable model provenance to bind to a complete feature workflow. */
    pub(crate) fn model_provenance_snapshot(&self) -> Result<ModelProvenance, AiEngineError> {
        let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
        if !self.shared.accepting_requests.load(Ordering::Acquire) {
            return Err(AiEngineError::new(
                "runtime_busy",
                "The local AI runtime is temporarily unavailable.",
                true,
            ));
        }
        if !self.shared.model_available.load(Ordering::Acquire) {
            return Err(AiEngineError::model_not_installed());
        }

        Ok(lock_unpoisoned(&self.shared.current_model).clone())
    }

    /**
     * Configures hardware acceleration before the first request starts the runtime.
     *
     * If the hardware acceleration setting has not changed, returns the current runtime information.
     * Else, returns the updated runtime information after applying the change,
     * or an error if the runtime already started and the setting cannot be applied.
     */
    pub(crate) fn configure_hardware_acceleration(
        &self,
        enabled: bool,
    ) -> Result<LocalAiRuntimeInfo, AiEngineError> {
        let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
        let current = self
            .shared
            .hardware_acceleration_enabled
            .load(Ordering::Acquire);

        if current == enabled {
            return Ok(self.runtime_info());
        }

        if self.shared.runtime_started.load(Ordering::Acquire) {
            return Err(AiEngineError::new(
                "runtime_already_started",
                "Hardware acceleration changes take effect after restarting the application.",
                false,
            ));
        }

        self.shared
            .hardware_acceleration_enabled
            .store(enabled, Ordering::Release);

        Ok(self.shared.update(|info| {
            info.hardware_acceleration_enabled = enabled;
        }))
    }

    /**
     * Submits an AI generation request to the local AI runtime.
     *
     * # Arguments
     * - `request`: The AI generation request to be submitted.
     *
     * # Returns
     * A handle to the submitted request, or an error if the request could not be accepted.
     */
    pub(crate) fn submit(
        &self,
        mut request: AiGenerationRequest,
    ) -> Result<AiRequestHandle, AiEngineError> {
        // ensure that only one request is submitted at a time
        let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
        request.request_id = Uuid::new_v4().to_string();

        if !self.shared.accepting_requests.load(Ordering::Acquire) {
            let error = AiEngineError::new(
                "runtime_busy",
                "The local AI runtime is temporarily unavailable.",
                true,
            );
            trace_request_rejected(&request, &error);
            return Err(error);
        }

        if !self.shared.model_available.load(Ordering::Acquire) {
            let error = AiEngineError::model_not_installed();
            trace_request_rejected(&request, &error);
            return Err(error);
        }

        let execution = match request.execution.clone() {
            Some(execution) => execution,
            None => {
                let error = AiEngineError::new(
                    "invalid_request",
                    "The local AI request is not bound to a model selection.",
                    false,
                );
                trace_request_rejected(&request, &error);
                return Err(error);
            }
        };
        let selected_model = lock_unpoisoned(&self.shared.current_model).clone();
        if execution.expected_model != selected_model {
            let error = model_selection_changed_error();
            trace_request_rejected(&request, &error);
            return Err(error);
        }

        if request.maximum_output_tokens == 0 || request.maximum_output_tokens > MAX_OUTPUT_TOKENS {
            let error = AiEngineError::new(
                "invalid_request",
                "The requested output length is invalid.",
                false,
            );
            trace_request_rejected(&request, &error);
            return Err(error);
        }

        if request.reasoning_mode == AiReasoningMode::Thinking
            && matches!(request.response_format, AiResponseFormat::JsonSchema { .. })
        {
            let error = AiEngineError::new(
                "invalid_schema",
                "Structured output cannot be combined with thinking mode.",
                false,
            );
            trace_request_rejected(&request, &error);
            return Err(error);
        }

        let request_id = request.request_id.clone();
        let cancellation = CancellationToken::new();
        let (event_sender, event_receiver) = tokio_mpsc::unbounded_channel();
        let (result_sender, result_receiver) = oneshot::channel();
        let queued = QueuedRequest {
            request,
            model_provenance: selected_model.clone(),
            accepted_at: Instant::now(),
            cancellation: cancellation.clone(),
            event_sender: event_sender.clone(),
            result_sender,
        };

        // store the cancellation token for this request
        lock_unpoisoned(&self.shared.cancellations).insert(request_id.clone(), cancellation);

        // send an event indicating that the request has been queued
        self.shared.update(|info| info.queued_request_count += 1);
        let _ = event_sender.send(AiGenerationEvent::Queued {
            request_id: request_id.clone(),
        });

        // attempt to send the request to the worker thread
        match self.sender.try_send(WorkerMessage::Generate(queued)) {
            Ok(()) => {
                self.shared.runtime_started.store(true, Ordering::Release);
                Ok(AiRequestHandle {
                    request_id,
                    model_provenance: selected_model,
                    event_receiver,
                    result_receiver,
                })
            }
            // if the request queue is full
            Err(TrySendError::Full(message)) => {
                let WorkerMessage::Generate(rejected) = message else {
                    unreachable!("submit only sends generation messages")
                };
                // remove the cancellation token and decrement the queued request count
                lock_unpoisoned(&self.shared.cancellations).remove(&request_id);
                self.shared.update(|info| {
                    info.queued_request_count = info.queued_request_count.saturating_sub(1);
                });
                let error =
                    AiEngineError::new("queue_full", "The local AI request queue is full.", true);
                trace_request_rejected(&rejected.request, &error);
                Err(error)
            }
            // if the worker thread has disconnected
            Err(TrySendError::Disconnected(message)) => {
                let WorkerMessage::Generate(rejected) = message else {
                    unreachable!("submit only sends generation messages")
                };
                // remove the cancellation token and decrement the queued request count
                lock_unpoisoned(&self.shared.cancellations).remove(&request_id);
                self.shared.update(|info| {
                    info.queued_request_count = info.queued_request_count.saturating_sub(1);
                });
                let error = AiEngineError::engine_unavailable();
                trace_request_rejected(&rejected.request, &error);
                Err(error)
            }
        }
    }

    /**
     * Cancels a previously submitted AI generation request.
     *
     * # Arguments
     * - `request_id`: The ID of the request to cancel.
     *
     * # Returns
     * `Ok(())` if the request was successfully cancelled, or an error if the request was not found.
     */
    pub(crate) fn cancel_request(&self, request_id: &str) -> Result<(), AiEngineError> {
        let cancellation = lock_unpoisoned(&self.shared.cancellations)
            .get(request_id)
            .cloned()
            .ok_or_else(|| {
                AiEngineError::new(
                    "request_not_found",
                    "The local AI request was not found.",
                    false,
                )
            })?;
        cancellation.cancel();

        Ok(())
    }

    /**
     * Cancels all pending AI generation requests and unloads the local AI model.
     *
     * # Returns
     * `Ok(())` if all requests were successfully cancelled and the model was unloaded,
     * or an error if the operation failed.
     */
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) async fn cancel_all_and_unload(&self) -> Result<(), AiEngineError> {
        {
            let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
            self.shared
                .accepting_requests
                .store(false, Ordering::Release);
            for cancellation in lock_unpoisoned(&self.shared.cancellations).values() {
                cancellation.cancel();
            }
        }

        let unload_result = self.request_unload().await;
        if unload_result.is_err() {
            let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
            self.shared
                .accepting_requests
                .store(true, Ordering::Release);
        }

        unload_result
    }

    /** Unloads the current model only when no request is active or queued. */
    pub(crate) async fn unload_if_idle(&self) -> Result<(), AiEngineError> {
        {
            let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
            let runtime_info = self.shared.snapshot();
            if !self.shared.accepting_requests.load(Ordering::Acquire)
                || !lock_unpoisoned(&self.shared.cancellations).is_empty()
                || runtime_info.active_request_id.is_some()
                || runtime_info.queued_request_count > 0
            {
                return Err(AiEngineError::new(
                    "runtime_busy",
                    "The local AI model cannot be changed while a request is active or queued.",
                    true,
                ));
            }
            self.shared
                .accepting_requests
                .store(false, Ordering::Release);
        }

        let unload_result = self.request_unload().await;
        if unload_result.is_err() {
            self.shared
                .accepting_requests
                .store(true, Ordering::Release);
        }

        unload_result
    }

    /** Requests the local AI model to unload. Returns an `AiEngineError` if the engine is unavailable. */
    async fn request_unload(&self) -> Result<(), AiEngineError> {
        let (acknowledgement, response) = oneshot::channel();
        let sender = self.sender.clone();
        tokio::task::spawn_blocking(move || sender.send(WorkerMessage::Unload { acknowledgement }))
            .await
            .map_err(|_| AiEngineError::engine_unavailable())?
            .map_err(|_| AiEngineError::engine_unavailable())?;

        response
            .await
            .map_err(|_| AiEngineError::engine_unavailable())?
    }

    /** Updates the selected model identity and its runtime availability. */
    pub(crate) fn set_selected_model(&self, provenance: &ModelProvenance, available: bool) {
        let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
        *lock_unpoisoned(&self.shared.current_model) = provenance.clone();
        self.shared
            .model_available
            .store(available, Ordering::Release);
        self.shared
            .accepting_requests
            .store(true, Ordering::Release);
        self.shared.update(|info| {
            info.model_id = provenance.model_id.clone();
            info.model_revision = provenance.model_revision.clone();
            info.status = if available {
                LocalAiRuntimeStatus::Unloaded
            } else {
                LocalAiRuntimeStatus::Unavailable
            };
            info.active_request_id = None;
            info.queued_request_count = 0;
            info.loaded_at = None;
            info.error = None;
        });
    }

    /**
     * Shuts down the local AI runtime, stopping the worker thread and cancelling any ongoing requests.
     */
    pub(crate) fn shutdown(&self) {
        {
            let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
            self.shared
                .accepting_requests
                .store(false, Ordering::Release);
            for cancellation in lock_unpoisoned(&self.shared.cancellations).values() {
                cancellation.cancel();
            }
        }

        let Some(worker) = lock_unpoisoned(&self.worker).take() else {
            return;
        };

        // send shutdown message to the worker thread
        let _ = self.sender.send(WorkerMessage::Shutdown);
        // wait for the worker thread to finish
        let _ = worker.join();
    }
}

impl Drop for LocalAiState {
    /**
     * Drops the local AI state, ensuring the runtime is properly shut down.
     */
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) struct AiRequestHandle {
    pub request_id: String,
    pub model_provenance: ModelProvenance,
    #[allow(dead_code)]
    pub event_receiver: tokio_mpsc::UnboundedReceiver<AiGenerationEvent>,
    result_receiver: oneshot::Receiver<Result<AiGenerationResult, AiEngineError>>,
}

impl AiRequestHandle {
    /** Awaits the result of the AI request. */
    pub(crate) async fn result(self) -> Result<AiGenerationResult, AiEngineError> {
        self.result_receiver
            .await
            .map_err(|_| AiEngineError::engine_unavailable())?
    }
}

/** Retrieves the current runtime information of the local AI model. */
#[tauri::command]
pub fn get_local_ai_runtime_info(state: State<'_, LocalAiState>) -> LocalAiRuntimeInfo {
    state.runtime_info()
}

/** Configures whether the local AI runtime may use hardware acceleration or not. */
#[tauri::command]
pub fn configure_local_ai_runtime(
    state: State<'_, LocalAiState>,
    hardware_acceleration_enabled: bool,
) -> Result<LocalAiRuntimeInfo, AiEngineError> {
    state.configure_hardware_acceleration(hardware_acceleration_enabled)
}

/** Tests the local AI runtime by performing a health check. */
#[tauri::command]
pub async fn test_local_ai_runtime(
    state: State<'_, LocalAiState>,
) -> Result<LocalAiHealthCheckResult, AiEngineError> {
    let expected_model = state.model_provenance_snapshot()?;
    let handle = state.submit(build_health_check_request_v1().bind(expected_model, None))?;
    let request_id = handle.request_id.clone();

    let result = match tokio::time::timeout(HEALTH_CHECK_TIMEOUT, handle.result()).await {
        Ok(result) => result?,
        Err(_) => {
            let _ = state.cancel_request(&request_id);
            return Err(AiEngineError::new(
                "health_check_timeout",
                "The local AI health check timed out.",
                true,
            ));
        }
    };

    if result.text.trim().is_empty() {
        return Err(AiEngineError::generation_failed(
            "The local AI model returned an empty response.",
        ));
    }

    Ok(LocalAiHealthCheckResult {
        runtime_info: state.runtime_info(),
        total_duration_ms: result.total_duration_ms,
        load_duration_ms: result.load_duration_ms,
        prompt_evaluation_duration_ms: result.prompt_evaluation_duration_ms,
        generation_duration_ms: result.generation_duration_ms,
        prompt_tokens: result.prompt_tokens,
        completion_tokens: result.completion_tokens,
        tokens_per_second: result.tokens_per_second,
        compute_backend: result.compute_backend,
        compute_device: result.compute_device,
        sampling_seed: result.sampling_seed,
        cold_start: result.cold_start,
    })
}

/**
 * Cancels an ongoing local AI request.
 *
 * # Arguments
 * - `request_id` - The ID of the request to cancel.
 * - `state` - The local AI state.
 *
 * # Returns
 * The current runtime information after cancelling the request.
 */
#[tauri::command]
pub fn cancel_local_ai_request(
    request_id: String,
    state: State<'_, LocalAiState>,
) -> Result<LocalAiRuntimeInfo, AiEngineError> {
    state.cancel_request(&request_id)?;
    Ok(state.runtime_info())
}

/**
 * Runs the worker loop that handles local AI requests.
 *
 * # Arguments
 * - `receiver` - The channel receiver for worker messages.
 * - `shared` - The shared runtime state.
 */
fn run_worker(
    receiver: Receiver<WorkerMessage>,
    shared: Arc<RuntimeShared>,
    backend_factory: InferenceBackendFactory,
    idle_unload_timeout: Duration,
) {
    let mut backend: Option<Box<dyn InferenceBackend>> = None;
    let mut loaded_model_provenance: Option<ModelProvenance> = None;
    let mut backend_factory = Some(backend_factory);
    let mut backend_initialization_error: Option<AiEngineError> = None;

    loop {
        // receive the next worker message
        let message = if backend
            .as_ref()
            .is_some_and(|backend| backend.is_model_loaded())
        {
            match receiver.recv_timeout(idle_unload_timeout) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    unload_model(&shared, &mut backend, &mut loaded_model_provenance);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match receiver.recv() {
                Ok(message) => message,
                Err(_) => break,
            }
        };

        // handle the received worker message, which could be a generate request, unload request, or shutdown signal
        match message {
            WorkerMessage::Generate(queued) => {
                shared.update(|info| {
                    info.queued_request_count = info.queued_request_count.saturating_sub(1);
                });
                if backend.is_none() && backend_initialization_error.is_none() {
                    if let Some(factory) = backend_factory.take() {
                        let hardware_acceleration_enabled =
                            shared.hardware_acceleration_enabled.load(Ordering::Acquire);
                        match factory(hardware_acceleration_enabled) {
                            Ok(created_backend) => backend = Some(created_backend),
                            Err(error) => backend_initialization_error = Some(error),
                        }
                    }
                }
                process_request(
                    &shared,
                    &mut backend,
                    &mut loaded_model_provenance,
                    backend_initialization_error.as_ref(),
                    queued,
                );
            }
            WorkerMessage::Unload { acknowledgement } => {
                unload_model(&shared, &mut backend, &mut loaded_model_provenance);
                let _ = acknowledgement.send(Ok(()));
            }
            WorkerMessage::Shutdown => {
                unload_model(&shared, &mut backend, &mut loaded_model_provenance);
                break;
            }
        }
    }
}

/**
 * Processes a queued local AI request.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 * - `backend` - The initialized inference backend, if available.
 * - `backend_initialization_error` - The error retained when backend initialization failed.
 * - `queued` - The queued request to process.
 */
fn process_request(
    shared: &RuntimeShared,
    backend: &mut Option<Box<dyn InferenceBackend>>,
    loaded_model_provenance: &mut Option<ModelProvenance>,
    backend_initialization_error: Option<&AiEngineError>,
    queued: QueuedRequest,
) {
    let request_id = queued.request.request_id.clone();
    let mut attempt_metrics = AiRequestAttemptMetrics::default();
    if queued.cancellation.is_cancelled() {
        finish_cancelled(shared, queued, &attempt_metrics);
        return;
    }

    let Some(backend) = backend.as_deref_mut() else {
        finish_error(
            shared,
            queued,
            backend_initialization_error
                .cloned()
                .unwrap_or_else(AiEngineError::model_load_failed),
            &attempt_metrics,
        );
        return;
    };

    let model_was_loaded = backend.is_model_loaded();
    attempt_metrics.cold_start = Some(!model_was_loaded);
    if model_was_loaded {
        let (compute_backend, compute_device) = backend.compute_selection();
        attempt_metrics.load_duration_ms = Some(0);
        attempt_metrics.compute_backend = Some(compute_backend);
        attempt_metrics.compute_device = compute_device;
    }

    if model_was_loaded && loaded_model_provenance.as_ref() != Some(&queued.model_provenance) {
        finish_error(
            shared,
            queued,
            model_selection_changed_error(),
            &attempt_metrics,
        );
        return;
    }

    // load the model if it is not already loaded
    if !model_was_loaded {
        shared.update(|info| {
            info.status = LocalAiRuntimeStatus::Loading;
            info.active_request_id = Some(request_id.clone());
            info.error = None;
        });
        let _ = queued.event_sender.send(AiGenerationEvent::Loading {
            request_id: request_id.clone(),
        });

        let selected_model = match resolve_model_identity(shared) {
            Ok(identity) => identity,
            Err(error) => {
                finish_error(shared, queued, error, &attempt_metrics);
                return;
            }
        };

        if selected_model.provenance() != queued.model_provenance {
            finish_error(
                shared,
                queued,
                model_selection_changed_error(),
                &attempt_metrics,
            );
            return;
        }

        let load_started_at = Instant::now();
        match backend.load_model(&selected_model.model_path) {
            Ok(()) => {
                *loaded_model_provenance = Some(selected_model.provenance());
                let load_duration_ms = duration_millis(load_started_at.elapsed());
                let (compute_backend, compute_device) = backend.compute_selection();
                attempt_metrics.load_duration_ms = Some(load_duration_ms);
                attempt_metrics.compute_backend = Some(compute_backend);
                attempt_metrics.compute_device = compute_device.clone();
                tracing::info!(
                    backend = ?compute_backend,
                    device = compute_device.as_deref().unwrap_or("default"),
                    load_duration_ms,
                    "Local AI model loaded"
                );
                shared.update(|info| {
                    info.loaded_at = Some(timestamp_now());
                    info.compute_backend = Some(compute_backend);
                    info.compute_device = compute_device;
                });
            }
            Err(error) => {
                attempt_metrics.load_duration_ms = Some(duration_millis(load_started_at.elapsed()));
                finish_error(shared, queued, error, &attempt_metrics);
                return;
            }
        }
    }

    if queued.cancellation.is_cancelled() {
        finish_cancelled(shared, queued, &attempt_metrics);
        return;
    }

    shared.update(|info| {
        info.status = LocalAiRuntimeStatus::Generating;
        info.active_request_id = Some(request_id.clone());
        info.error = None;
    });
    let _ = queued.event_sender.send(AiGenerationEvent::Started {
        request_id: request_id.clone(),
    });

    let result = backend
        .generate(&queued.request, &queued.cancellation, &queued.event_sender)
        .map(|mut result| {
            result.load_duration_ms = attempt_metrics.load_duration_ms.unwrap_or(0);
            result.compute_backend = attempt_metrics
                .compute_backend
                .unwrap_or(LocalAiComputeBackend::Cpu);
            result.compute_device = attempt_metrics.compute_device.clone();
            result.cold_start = attempt_metrics.cold_start.unwrap_or(false);
            result
        });

    match result {
        Ok(result) => finish_success(shared, queued, result),
        Err(error) if error.code == "cancelled" => {
            finish_cancelled(shared, queued, &attempt_metrics)
        }
        Err(error) => finish_error(shared, queued, error, &attempt_metrics),
    }
}

/**
 * Resolves the complete identity of the installed selected local AI model.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 *
 * # Returns
 * The selected model identity, or an `AiEngineError` when the model is unavailable.
 */
fn resolve_model_identity(shared: &RuntimeShared) -> Result<SelectedModelIdentity, AiEngineError> {
    if !shared.model_available.load(Ordering::Acquire) {
        return Err(AiEngineError::model_not_installed());
    }

    (shared.model_identity_resolver)().map_err(|_| {
        shared.model_available.store(false, Ordering::Release);
        AiEngineError::model_not_installed()
    })
}

fn model_selection_changed_error() -> AiEngineError {
    AiEngineError::new(
        "model_selection_changed",
        "The selected local AI model changed before the request could start.",
        true,
    )
}

/**
 * Generates text using the local AI model based on the provided request.
 *
 * # Arguments
 * - `backend` - The initialized Llama backend.
 * - `model` - The currently loaded Llama model.
 * - `request` - The generation request containing the prompt and parameters.
 * - `cancellation` - A token to signal request cancellation.
 * - `event_sender` - A channel to emit generation events.
 *
 * # Returns
 * The generation result if successful, or an `AiEngineError` if generation fails.
 */
fn generate(
    backend: &LlamaBackend,
    model: &LlamaModel,
    request: &AiGenerationRequest,
    cancellation: &CancellationToken,
    event_sender: &tokio_mpsc::UnboundedSender<AiGenerationEvent>,
) -> Result<AiGenerationResult, AiEngineError> {
    let execution = request.execution.as_ref().ok_or_else(|| {
        AiEngineError::new(
            "invalid_request",
            "The local AI request is not bound to a model selection.",
            false,
        )
    })?;
    let prompt = render_qwen_chatml(&request.messages, request.reasoning_mode)?;
    let prompt_tokens = model.vocab().tokenize(prompt.as_bytes(), true, true);
    // validate that the prompt fits within the model's context window
    validate_context_window(prompt_tokens.len(), request.maximum_output_tokens)?;

    let mut context = model
        .new_context(backend, inference_context_params())
        .map_err(|e| {
            tracing::warn!(
                error = %e,
                "Failed to create the local AI context"
            );
            AiEngineError::generation_failed("The local AI context could not be created.")
        })?;

    let prompt_evaluation_started_at = Instant::now();
    decode_prompt(&mut context, &prompt_tokens, cancellation)?;
    let prompt_evaluation_duration = prompt_evaluation_started_at.elapsed();
    let mut sampler = create_sampler(model, request)?;
    let mut batch = LlamaBatch::new(BATCH_SIZE as usize, 1);
    let mut utf8 = Utf8Accumulator::default();
    let mut answer = AnswerAccumulator::new(request.reasoning_mode);
    let mut final_text = String::new();
    let mut completion_tokens = 0_u32;
    let generation_started_at = Instant::now();

    while completion_tokens < request.maximum_output_tokens {
        if cancellation.is_cancelled() {
            return Err(AiEngineError::request_cancelled());
        }

        let token = sampler.sample(&context, -1);
        // check if the token is the end-of-generation token
        if model.vocab().is_eog(token) {
            break;
        }

        completion_tokens += 1;
        let token_bytes = model.vocab().token_to_piece(token, false, None);
        // emit every complete UTF-8 sequence as it becomes available
        for text in utf8.push(&token_bytes) {
            emit_answer_text(
                &request.request_id,
                &mut answer,
                &mut final_text,
                &text,
                event_sender,
            );
        }

        if completion_tokens >= request.maximum_output_tokens {
            break;
        }

        batch.clear();
        let position = prompt_tokens
            .len()
            .saturating_add(completion_tokens.saturating_sub(1) as usize);
        let position = i32::try_from(position).map_err(|_| {
            AiEngineError::generation_failed("The local AI context position is invalid.")
        })?;
        batch.add(token, position, &[0], true).map_err(|_| {
            AiEngineError::generation_failed("The local AI response could not be processed.")
        })?;
        context.decode(&mut batch).map_err(|error| {
            tracing::warn!(
                error = %error,
                "Failed to decode a local AI token"
            );
            AiEngineError::generation_failed("The local AI response could not be generated.")
        })?;
    }
    let generation_duration = generation_started_at.elapsed();

    // emit any remaining UTF-8 sequences after generation is complete
    if let Some(text) = utf8.finish() {
        emit_answer_text(
            &request.request_id,
            &mut answer,
            &mut final_text,
            &text,
            event_sender,
        );
    }

    validate_final_answer(request.reasoning_mode, &answer)?;

    let final_text = final_text.trim().to_string();
    if matches!(request.response_format, AiResponseFormat::JsonSchema { .. })
        && serde_json::from_str::<Value>(&final_text).is_err()
    {
        return Err(AiEngineError::generation_failed(
            "The local AI model returned invalid structured output.",
        ));
    }

    Ok(AiGenerationResult {
        text: final_text,
        model_provenance: execution.expected_model.clone(),
        prompt_version: request.contract.version.to_string(),
        reasoning_mode: request.reasoning_mode,
        sampling_seed: effective_sampling_seed(request),
        total_duration_ms: 0,
        load_duration_ms: 0,
        prompt_evaluation_duration_ms: duration_millis(prompt_evaluation_duration),
        generation_duration_ms: duration_millis(generation_duration),
        prompt_tokens: prompt_tokens.len() as u32,
        completion_tokens,
        tokens_per_second: calculate_tokens_per_second(completion_tokens, generation_duration),
        compute_backend: LocalAiComputeBackend::Cpu,
        compute_device: None,
        cold_start: false,
    })
}

/** Builds the context parameters shared by the GPU probe and actual generation. */
fn inference_context_params() -> LlamaContextParams {
    let thread_count = inference_thread_count();
    LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(CONTEXT_SIZE))
        .with_n_batch(BATCH_SIZE)
        .with_n_ubatch(BATCH_SIZE)
        .with_n_threads(thread_count)
        .with_n_threads_batch(thread_count)
}

/**
 * Decodes the given prompt tokens using the local AI context.
 *
 * # Arguments
 * - `context` - The Llama context used for decoding.
 * - `tokens` - The prompt tokens to decode.
 * - `cancellation` - A token to signal request cancellation.
 *
 * # Returns
 * `Ok(())` if decoding is successful, or an `AiEngineError` if the process fails.
 */
fn decode_prompt(
    context: &mut llama_cpp_2::context::LlamaContext<'_>,
    tokens: &[llama_cpp_2::token::LlamaToken],
    cancellation: &CancellationToken,
) -> Result<(), AiEngineError> {
    for (chunk_index, chunk) in tokens.chunks(BATCH_SIZE as usize).enumerate() {
        if cancellation.is_cancelled() {
            return Err(AiEngineError::request_cancelled());
        }

        let mut batch = LlamaBatch::new(BATCH_SIZE as usize, 1);
        let chunk_start = chunk_index * BATCH_SIZE as usize;
        for (offset, token) in chunk.iter().copied().enumerate() {
            let absolute_position = chunk_start + offset;
            let position = i32::try_from(absolute_position).map_err(|_| {
                AiEngineError::generation_failed("The local AI context position is invalid.")
            })?;
            // true if this is the last token in the sequence
            let logits = absolute_position + 1 == tokens.len();
            batch.add(token, position, &[0], logits).map_err(|_| {
                AiEngineError::generation_failed("The local AI prompt could not be processed.")
            })?;
        }

        context.decode(&mut batch).map_err(|error| {
            tracing::warn!(
                error = %error,
                "Failed to decode the local AI prompt"
            );
            AiEngineError::generation_failed("The local AI prompt could not be processed.")
        })?;
    }

    Ok(())
}

/**
 * Creates a Llama sampler based on the model and generation request.
 *
 * Router and planner JSON uses grammar-constrained greedy sampling so identical
 * inputs produce identical choices. Other structured generation and user-visible
 * prose retain the configured creative samplers:
 * - Grammar sampler if the response format is a JSON schema
 * - Penalties sampler to control repetition and token penalties
 * - Top-k sampler to consider only the top tokens at each step
 * - Top-p sampler to consider a cumulative probability of tokens
 * - Temperature sampler to control randomness
 * - Distribution sampler to control token distribution
 *
 * # Arguments
 * - `model` - The Llama model used for sampling.
 * - `request` - The AI generation request containing reasoning mode and response format.
 *
 * # Returns
 * A `LlamaSampler` instance if the sampler is successfully created,
 * or an `AiEngineError` if the process fails.
 */
fn create_sampler(
    model: &LlamaModel,
    request: &AiGenerationRequest,
) -> Result<LlamaSampler, AiEngineError> {
    // temperature and top-p settings based on the reasoning mode:
    // Higher temperature means more randomness in the generated text,
    // which means the generated text will be less predictable, but more creative.
    // Higher top-p means more diversity in the generated text,
    // which means more lower-probability tokens will be considered during generation.
    let (temperature, top_p) = match request.reasoning_mode {
        AiReasoningMode::Thinking => (THINKING_TEMPERATURE, THINKING_TOP_P),
        AiReasoningMode::NonThinking => (NON_THINKING_TEMPERATURE, NON_THINKING_TOP_P),
    };

    let mut samplers = Vec::new();
    if let AiResponseFormat::JsonSchema { schema } = &request.response_format {
        let grammar = json_schema_to_grammar(schema).map_err(|_| {
            AiEngineError::new(
                "invalid_schema",
                "The structured-output schema is invalid.",
                false,
            )
        })?;
        samplers.push(LlamaSampler::grammar(model, &grammar, "root").map_err(|_| {
            AiEngineError::new(
                "invalid_schema",
                "The structured-output schema is not supported.",
                false,
            )
        })?);
        if uses_greedy_structured_sampling(request) {
            samplers.push(LlamaSampler::greedy());
            return Ok(LlamaSampler::chain(samplers, false));
        }
    }
    samplers.push(LlamaSampler::penalties(
        model.n_vocab(),
        SAMPLING_PENALTY_LAST_N,
        SAMPLING_REPEAT_PENALTY,
        SAMPLING_FREQUENCY_PENALTY,
        SAMPLING_PRESENCE_PENALTY,
    ));
    // top-k sampling: consider only the top 20 tokens at each step
    samplers.push(LlamaSampler::top_k(SAMPLING_TOP_K));
    samplers.push(LlamaSampler::top_p(top_p, SAMPLING_MINIMUM_KEEP));
    samplers.push(LlamaSampler::temp(temperature));
    let sampling_seed = request
        .execution
        .as_ref()
        .and_then(|execution| execution.sampling_seed)
        .unwrap_or(u32::MAX);
    samplers.push(LlamaSampler::dist(sampling_seed));

    Ok(LlamaSampler::chain(samplers, false))
}

/** Returns whether this request is a deterministic structured chat request. */
fn uses_greedy_structured_sampling(request: &AiGenerationRequest) -> bool {
    matches!(
        request.contract.version,
        CHAT_TOOL_ROUTER_PROMPT_VERSION_V2 | CHAT_QUERY_PLANNER_PROMPT_VERSION_V2
    ) && matches!(request.response_format, AiResponseFormat::JsonSchema { .. })
}

/** Returns the seed that actually influences sampling for this request. */
fn effective_sampling_seed(request: &AiGenerationRequest) -> Option<u32> {
    (!uses_greedy_structured_sampling(request))
        .then(|| {
            request
                .execution
                .as_ref()
                .and_then(|execution| execution.sampling_seed)
        })
        .flatten()
}

/**
 * Renders a chat prompt in the Qwen ChatML format based on the provided messages and reasoning mode.
 *
 * # Arguments
 * - `messages` - A slice of `AiMessage` representing the conversation history.
 * - `reasoning_mode` - The reasoning mode to determine how the assistant should think.
 *
 * # Returns
 * The formatted chat prompt, or an `AiEngineError` if the process fails.
 */
fn render_qwen_chatml(
    messages: &[AiMessage],
    reasoning_mode: AiReasoningMode,
) -> Result<String, AiEngineError> {
    let mut prompt = String::new();
    for message in messages {
        if message.content.contains("<|im_start|>") || message.content.contains("<|im_end|>") {
            return Err(AiEngineError::new(
                "invalid_request",
                "The local AI message contains reserved model tokens.",
                false,
            ));
        }

        prompt.push_str("<|im_start|>");
        prompt.push_str(message.role.as_str());
        prompt.push('\n');
        prompt.push_str(&message.content);
        prompt.push_str("<|im_end|>\n");
    }

    prompt.push_str("<|im_start|>assistant\n");
    // if the reasoning mode is thinking, add the <think> tag,
    // otherwise, append an empty <think> tag block
    match reasoning_mode {
        AiReasoningMode::Thinking => prompt.push_str("<think>\n"),
        AiReasoningMode::NonThinking => prompt.push_str("<think>\n\n</think>\n\n"),
    }

    Ok(prompt)
}

/**
 * Emits a text delta event for the given answer and updates the final text.
 *
 * Pushes the answer text to the accumulator and emits a text delta event if applicable,
 * so that the final text remains up-to-date with the latest answer content.
 *
 * # Arguments
 * - `request_id` - The ID of the request being processed.
 * - `answer` - The mutable reference to the `AnswerAccumulator`.
 * - `final_text` - The mutable reference to the final accumulated text.
 * - `text` - The new text to be added.
 * - `event_sender` - The sender for AI generation events.
 */
fn emit_answer_text(
    request_id: &str,
    answer: &mut AnswerAccumulator,
    final_text: &mut String,
    text: &str,
    event_sender: &tokio_mpsc::UnboundedSender<AiGenerationEvent>,
) {
    if let Some(delta) = answer.push(text) {
        if !delta.is_empty() {
            final_text.push_str(&delta);
            let _ = event_sender.send(AiGenerationEvent::TextDelta {
                request_id: request_id.to_string(),
                text: delta,
            });
        }
    }
}

/**
 * Handles the successful completion of an AI generation request.
 *
 * Updates the runtime status, emits a completion event, and sends the result back to the requester.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 * - `queued` - The queued request being processed.
 * - `result` - The result of the AI generation.
 */
fn finish_success(shared: &RuntimeShared, queued: QueuedRequest, mut result: AiGenerationResult) {
    let request_id = queued.request.request_id.clone();
    result.total_duration_ms = duration_millis(queued.accepted_at.elapsed());
    lock_unpoisoned(&shared.cancellations).remove(&request_id);
    shared.update(|info| {
        info.status = LocalAiRuntimeStatus::Ready;
        info.active_request_id = None;
        info.last_used_at = Some(timestamp_now());
        info.error = None;
    });
    trace_request_completed(&queued.request, &result);

    let _ = queued.event_sender.send(AiGenerationEvent::Completed {
        request_id,
        result: result.clone(),
    });
    let _ = queued.result_sender.send(Ok(result));
}

/**
 * Handles the cancellation of an AI generation request.
 *
 * Updates the runtime status, emits a cancellation event, and sends an error back to the requester.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 * - `queued` - The queued request being processed.
 */
fn finish_cancelled(
    shared: &RuntimeShared,
    queued: QueuedRequest,
    metrics: &AiRequestAttemptMetrics,
) {
    let request_id = queued.request.request_id.clone();
    let error = AiEngineError::request_cancelled();
    lock_unpoisoned(&shared.cancellations).remove(&request_id);
    shared.update(|info| {
        info.status = if info.loaded_at.is_some() {
            LocalAiRuntimeStatus::Ready
        } else if shared.model_available.load(Ordering::Acquire) {
            LocalAiRuntimeStatus::Unloaded
        } else {
            LocalAiRuntimeStatus::Unavailable
        };
        info.active_request_id = None;
        info.last_used_at = Some(timestamp_now());
        info.error = None;
    });
    trace_request_failed(&queued, &error, "cancelled", metrics);

    let _ = queued
        .event_sender
        .send(AiGenerationEvent::Cancelled { request_id });
    let _ = queued.result_sender.send(Err(error));
}

/**
 * Handles the error case of an AI generation request.
 *
 * Updates the runtime status, emits an error event, and sends the error back to the requester.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 * - `queued` - The queued request being processed.
 * - `error` - The error that occurred during AI generation.
 */
fn finish_error(
    shared: &RuntimeShared,
    queued: QueuedRequest,
    error: AiEngineError,
    metrics: &AiRequestAttemptMetrics,
) {
    let request_id = queued.request.request_id.clone();
    lock_unpoisoned(&shared.cancellations).remove(&request_id);
    shared.update(|info| {
        info.status = LocalAiRuntimeStatus::Error;
        info.active_request_id = None;
        info.last_used_at = Some(timestamp_now());
        info.error = Some(error.clone());
    });
    trace_request_failed(&queued, &error, "failed", metrics);

    let _ = queued.event_sender.send(AiGenerationEvent::Error {
        request_id,
        error: error.clone(),
    });
    let _ = queued.result_sender.send(Err(error));
}

/** Emits one privacy-safe structured event for a completed request. */
fn trace_request_completed(request: &AiGenerationRequest, result: &AiGenerationResult) {
    tracing::info!(
        event = "local_ai_request_finished",
        outcome = "completed",
        error_code = "",
        request_id = %request.request_id,
        purpose = request.contract.purpose.as_str(),
        model_id = %result.model_provenance.model_id,
        model_revision = %result.model_provenance.model_revision,
        model_sha256 = %result.model_provenance.model_sha256,
        quantization = %result.model_provenance.quantization,
        prompt_version = %result.prompt_version,
        reasoning_mode = result.reasoning_mode.as_str(),
        sampling_seed = ?result.sampling_seed,
        total_duration_ms = result.total_duration_ms,
        load_duration_ms = result.load_duration_ms,
        prompt_evaluation_duration_ms = result.prompt_evaluation_duration_ms,
        generation_duration_ms = result.generation_duration_ms,
        prompt_tokens = result.prompt_tokens,
        completion_tokens = result.completion_tokens,
        tokens_per_second = result.tokens_per_second,
        compute_backend = result.compute_backend.as_str(),
        compute_device = result.compute_device.as_deref().unwrap_or(""),
        run_kind = if result.cold_start { "cold" } else { "warm" },
        "Local AI request finished"
    );
}

/** Emits one privacy-safe structured event for an accepted request that did not complete. */
fn trace_request_failed(
    queued: &QueuedRequest,
    error: &AiEngineError,
    outcome: &'static str,
    metrics: &AiRequestAttemptMetrics,
) {
    let sampling_seed = effective_sampling_seed(&queued.request);
    tracing::warn!(
        event = "local_ai_request_finished",
        outcome,
        error_code = %error.code,
        request_id = %queued.request.request_id,
        purpose = queued.request.contract.purpose.as_str(),
        model_id = %queued.model_provenance.model_id,
        model_revision = %queued.model_provenance.model_revision,
        model_sha256 = %queued.model_provenance.model_sha256,
        quantization = %queued.model_provenance.quantization,
        prompt_version = queued.request.contract.version,
        reasoning_mode = queued.request.reasoning_mode.as_str(),
        sampling_seed = ?sampling_seed,
        total_duration_ms = duration_millis(queued.accepted_at.elapsed()),
        load_duration_ms = ?metrics.load_duration_ms,
        prompt_evaluation_duration_ms = ?Option::<u64>::None,
        generation_duration_ms = ?Option::<u64>::None,
        prompt_tokens = ?Option::<u32>::None,
        completion_tokens = ?Option::<u32>::None,
        tokens_per_second = ?Option::<f64>::None,
        compute_backend = metrics
            .compute_backend
            .map(LocalAiComputeBackend::as_str)
            .unwrap_or(""),
        compute_device = metrics.compute_device.as_deref().unwrap_or(""),
        run_kind = metrics
            .cold_start
            .map(|cold| if cold { "cold" } else { "warm" })
            .unwrap_or(""),
        "Local AI request finished"
    );
}

/** Emits a terminal event for a request rejected before it entered the queue. */
fn trace_request_rejected(request: &AiGenerationRequest, error: &AiEngineError) {
    let execution = request.execution.as_ref();
    let model = execution.map(|execution| &execution.expected_model);
    tracing::warn!(
        event = "local_ai_request_finished",
        outcome = "rejected",
        error_code = %error.code,
        request_id = %request.request_id,
        purpose = request.contract.purpose.as_str(),
        model_id = model.map(|model| model.model_id.as_str()).unwrap_or(""),
        model_revision = model
            .map(|model| model.model_revision.as_str())
            .unwrap_or(""),
        model_sha256 = model
            .map(|model| model.model_sha256.as_str())
            .unwrap_or(""),
        quantization = model
            .map(|model| model.quantization.as_str())
            .unwrap_or(""),
        prompt_version = request.contract.version,
        reasoning_mode = request.reasoning_mode.as_str(),
        sampling_seed = ?effective_sampling_seed(request),
        total_duration_ms = 0_u64,
        load_duration_ms = ?Option::<u64>::None,
        prompt_evaluation_duration_ms = ?Option::<u64>::None,
        generation_duration_ms = ?Option::<u64>::None,
        prompt_tokens = ?Option::<u32>::None,
        completion_tokens = ?Option::<u32>::None,
        tokens_per_second = ?Option::<f64>::None,
        compute_backend = "",
        compute_device = "",
        run_kind = "",
        "Local AI request finished"
    );
}

/**
 * Unloads the currently loaded AI model.
 *
 * Updates the runtime status to reflect the unloading process and clears the model from memory.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 * - `backend` - The backend that owns the model to be unloaded.
 */
fn unload_model(
    shared: &RuntimeShared,
    backend: &mut Option<Box<dyn InferenceBackend>>,
    loaded_model_provenance: &mut Option<ModelProvenance>,
) {
    if !backend
        .as_ref()
        .is_some_and(|backend| backend.is_model_loaded())
    {
        *loaded_model_provenance = None;
        shared.update(|info| {
            info.status = if shared.model_available.load(Ordering::Acquire) {
                LocalAiRuntimeStatus::Unloaded
            } else {
                LocalAiRuntimeStatus::Unavailable
            };
            info.active_request_id = None;
            info.loaded_at = None;
        });
        return;
    }

    shared.update(|info| {
        info.status = LocalAiRuntimeStatus::Unloading;
        info.active_request_id = None;
    });

    if let Some(backend) = backend.as_deref_mut() {
        backend.unload_model();
    }
    *loaded_model_provenance = None;

    shared.update(|info| {
        info.status = if shared.model_available.load(Ordering::Acquire) {
            LocalAiRuntimeStatus::Unloaded
        } else {
            LocalAiRuntimeStatus::Unavailable
        };
        info.loaded_at = None;
        info.error = None;
    });

    tracing::info!("Local AI model unloaded");
}

/**
 * Returns how many CPU threads llama.cpp should use for inference.
 *
 * Calculates the number of CPU threads available, leaving at least one thread free for other tasks.
 * Uses at least 1, but no more than 8 threads for inference.
 */
fn inference_thread_count() -> i32 {
    let physical = sysinfo::System::new_all()
        .physical_core_count()
        .unwrap_or_else(|| {
            thread::available_parallelism()
                .map(|count| count.get())
                .unwrap_or(1)
        });
    let available_for_inference = physical.saturating_sub(1).clamp(1, 8);

    i32::try_from(available_for_inference).unwrap_or(1)
}

/** Returns a bounded FIFO channel for requests.
 *
 * # Returns
 * A tuple containing the sender and receiver ends of the channel.
 */
fn bounded_request_queue<T>(capacity: usize) -> (SyncSender<T>, Receiver<T>) {
    mpsc::sync_channel(capacity)
}

/**
 * Validates that the total token count does not exceed the model's context size.
 *
 * # Parameters
 * - `prompt_token_count`: The number of tokens in the prompt.
 * - `maximum_output_tokens`: The maximum number of tokens allowed for the output.
 *
 * # Returns
 * `Ok(())` if the total token count is within the model's context size, or
 * an `AiEngineError` if it exceeds the context size.
*/
fn validate_context_window(
    prompt_token_count: usize,
    maximum_output_tokens: u32,
) -> Result<(), AiEngineError> {
    // calculate the required total token count by adding the prompt and output tokens
    let total_tokens = prompt_token_count.saturating_add(maximum_output_tokens as usize);
    if total_tokens > CONTEXT_SIZE as usize {
        Err(AiEngineError::new(
            "prompt_too_large",
            "The prompt is too large for the local model context.",
            false,
        ))
    } else {
        Ok(())
    }
}
/** Returns the current timestamp as an RFC 3339 formatted string. */
fn timestamp_now() -> String {
    Utc::now().to_rfc3339()
}

/** Returns the given duration in milliseconds. */
fn duration_millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/** Calculates completion-token throughput without producing non-finite values. */
fn calculate_tokens_per_second(completion_tokens: u32, duration: Duration) -> f64 {
    let seconds = duration.as_secs_f64();
    if completion_tokens == 0 || seconds <= f64::EPSILON {
        0.0
    } else {
        f64::from(completion_tokens) / seconds
    }
}

/**
 * Locks the given mutex and returns access to its protected value, even if the mutex was poisoned.
 *
 * Returns a `MutexGuard` to the protected value if the lock is not poisoned,
 * or recovers the inner value if it is poisoned.
 */
fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/**
 * Safely converts llama.cpp token bytes into streamable UTF-8 strings.
 *
 * `pending` stores bytes that cannot yet be converted into valid UTF-8 strings.
 */
#[derive(Default)]
struct Utf8Accumulator {
    pending: Vec<u8>,
}

impl Utf8Accumulator {
    /** Pushes new bytes into the accumulator and returns any complete UTF-8 strings.
     *
     * # Arguments
     * - `bytes`: The new bytes to be added to the accumulator.
     *
     * # Returns
     * A vector of valid UTF-8 strings extracted from the accumulated bytes.
     */
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        // append the new bytes to the pending buffer
        self.pending.extend_from_slice(bytes);
        let mut output = Vec::new();
        loop {
            // try to convert the pending buffer into a valid UTF-8 string
            match std::str::from_utf8(&self.pending) {
                Ok(valid) => {
                    if !valid.is_empty() {
                        output.push(valid.to_string());
                    }
                    self.pending.clear();
                    break;
                }
                Err(error) => {
                    let valid_up_to = error.valid_up_to();
                    // if there is a valid UTF-8 prefix, emit it and remove it from the pending buffer
                    if valid_up_to > 0 {
                        output.push(
                            String::from_utf8_lossy(&self.pending[..valid_up_to]).into_owned(),
                        );
                        self.pending.drain(..valid_up_to);
                        continue;
                    }
                    // if no valid UTF-8 prefix is found
                    match error.error_len() {
                        Some(invalid_length) => {
                            output.push("\u{FFFD}".to_string());
                            self.pending.drain(..invalid_length.min(self.pending.len()));
                        }
                        None => break,
                    }
                }
            }
        }

        output
    }

    /** Finishes the conversion and returns any remaining valid UTF-8 string.
     *
     * # Returns
     * The remaining valid UTF-8 string, or `None` if there are no pending bytes.
     */
    fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            None
        } else {
            let pending = std::mem::take(&mut self.pending);
            Some(String::from_utf8_lossy(&pending).into_owned())
        }
    }
}

/** Accumulates answer text while hiding intermediate thinking text.
 *
 * # Fields
 * - `thinking`: Indicates if the AI is currently in the thinking state.
 * - `final_answer`: Indicates if the final answer has been reached.
 * - `pending`: Stores text that is pending until the thinking block is closed.
 */
struct AnswerAccumulator {
    thinking: bool,
    final_answer: bool,
    pending: String,
}

impl AnswerAccumulator {
    /** Creates a new `AnswerAccumulator` with the specified reasoning mode. */
    fn new(mode: AiReasoningMode) -> Self {
        Self {
            thinking: mode == AiReasoningMode::Thinking,
            final_answer: mode == AiReasoningMode::NonThinking,
            pending: String::new(),
        }
    }

    /** Pushes new text into the accumulator and returns any visible text.
     *
     * # Arguments
     * - `text`: The new text to be added to the accumulator.
     *
     * # Returns
     * A string containing the visible text, or `None` if the text is hidden within a thinking block.
     */
    fn push(&mut self, text: &str) -> Option<String> {
        if !self.thinking || self.final_answer {
            return Some(text.to_string());
        }

        self.pending.push_str(text);
        // if the closing thinking marker is found, extract the final answer text
        if let Some(marker_position) = self.pending.find("</think>") {
            let final_start = marker_position + "</think>".len();
            let final_text = self.pending[final_start..].to_string();
            self.pending.clear();
            self.final_answer = true;

            Some(final_text)
        } else {
            None
        }
    }

    /** Checks if the final answer has been reached. */
    fn is_final_answer(&self) -> bool {
        self.final_answer
    }
}

/** Validates that thinking generation reached a visible final-answer block. */
fn validate_final_answer(
    reasoning_mode: AiReasoningMode,
    answer: &AnswerAccumulator,
) -> Result<(), AiEngineError> {
    if reasoning_mode == AiReasoningMode::Thinking && !answer.is_final_answer() {
        Err(AiEngineError::generation_failed(
            "The local AI model did not produce a final answer.",
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
