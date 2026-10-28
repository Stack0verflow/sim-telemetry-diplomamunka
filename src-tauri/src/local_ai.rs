use std::{
    collections::HashMap,
    num::NonZeroU32,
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
    json_schema_to_grammar,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaModel},
    sampling::LlamaSampler,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::{mpsc as tokio_mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::local_model::{installed_model_path, local_model_id};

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
const IDLE_UNLOAD_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/** The timeout for the health check request. */
const HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/**
 * The Tauri event name emitted whenever runtime information changes,
 * e.g. when the model is loaded, unloaded, or encounters an error.
 */
const RUNTIME_STATUS_EVENT: &str = "local_ai_runtime_status_changed";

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
    fn new(code: &str, message: &str, retryable: bool) -> Self {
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
    pub active_request_id: Option<String>,
    pub queued_request_count: usize,
    pub loaded_at: Option<String>,
    pub last_used_at: Option<String>,
    pub error: Option<AiEngineError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAiHealthCheckResult {
    pub runtime_info: LocalAiRuntimeInfo,
    pub total_duration_ms: u64,
    pub load_duration_ms: u64,
    pub generation_duration_ms: u64,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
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

#[derive(Debug, Clone)]
pub(crate) struct AiGenerationRequest {
    pub request_id: String,
    pub purpose: AiPurpose,
    pub messages: Vec<AiMessage>,
    pub reasoning_mode: AiReasoningMode,
    pub response_format: AiResponseFormat,
    pub maximum_output_tokens: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct AiGenerationResult {
    pub text: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub load_duration_ms: u64,
    pub generation_duration_ms: u64,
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
    cancellation: CancellationToken,
    event_sender: tokio_mpsc::UnboundedSender<AiGenerationEvent>,
    result_sender: oneshot::Sender<Result<AiGenerationResult, AiEngineError>>,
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
 * This struct holds the application handle, runtime information, cancellation tokens
 * and flags for request acceptance and model availability.
 */
struct RuntimeShared {
    app_handle: AppHandle,
    info: Mutex<LocalAiRuntimeInfo>,
    cancellations: Mutex<HashMap<String, CancellationToken>>,
    submission_gate: Mutex<()>,
    accepting_requests: AtomicBool,
    model_available: AtomicBool,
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
        let _ = self.app_handle.emit(RUNTIME_STATUS_EVENT, snapshot.clone());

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
        let model_available = installed_model_path(&app_handle).is_ok();
        let shared = Arc::new(RuntimeShared {
            app_handle,
            info: Mutex::new(LocalAiRuntimeInfo {
                status: if model_available {
                    LocalAiRuntimeStatus::Unloaded
                } else {
                    LocalAiRuntimeStatus::Unavailable
                },
                model_id: local_model_id().to_string(),
                active_request_id: None,
                queued_request_count: 0,
                loaded_at: None,
                last_used_at: None,
                error: None,
            }),
            cancellations: Mutex::new(HashMap::new()),
            submission_gate: Mutex::new(()),
            accepting_requests: AtomicBool::new(true),
            model_available: AtomicBool::new(model_available),
        });

        let (sender, receiver) = bounded_request_queue();
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("local-ai-worker".to_string())
            .spawn(move || run_worker(receiver, worker_shared))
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

        if request.maximum_output_tokens == 0 || request.maximum_output_tokens > MAX_OUTPUT_TOKENS {
            return Err(AiEngineError::new(
                "invalid_request",
                "The requested output length is invalid.",
                false,
            ));
        }

        if request.reasoning_mode == AiReasoningMode::Thinking
            && matches!(request.response_format, AiResponseFormat::JsonSchema { .. })
        {
            return Err(AiEngineError::new(
                "invalid_schema",
                "Structured output cannot be combined with thinking mode.",
                false,
            ));
        }

        // assign a unique ID to the request
        request.request_id = Uuid::new_v4().to_string();

        let request_id = request.request_id.clone();
        let cancellation = CancellationToken::new();
        let (event_sender, event_receiver) = tokio_mpsc::unbounded_channel();
        let (result_sender, result_receiver) = oneshot::channel();
        let queued = QueuedRequest {
            request,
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
            Ok(()) => Ok(AiRequestHandle {
                request_id,
                event_receiver,
                result_receiver,
            }),
            // if the request queue is full
            Err(TrySendError::Full(_)) => {
                // remove the cancellation token and decrement the queued request count
                lock_unpoisoned(&self.shared.cancellations).remove(&request_id);
                self.shared.update(|info| {
                    info.queued_request_count = info.queued_request_count.saturating_sub(1);
                });
                Err(AiEngineError::new(
                    "queue_full",
                    "The local AI request queue is full.",
                    true,
                ))
            }
            // if the worker thread has disconnected
            Err(TrySendError::Disconnected(_)) => {
                // remove the cancellation token and decrement the queued request count
                lock_unpoisoned(&self.shared.cancellations).remove(&request_id);
                self.shared.update(|info| {
                    info.queued_request_count = info.queued_request_count.saturating_sub(1);
                });
                Err(AiEngineError::engine_unavailable())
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
    pub(crate) async fn cancel_all_and_unload(&self) -> Result<(), AiEngineError> {
        {
            let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
            self.shared.accepting_requests
                .store(false, Ordering::Release);
            for cancellation in lock_unpoisoned(&self.shared.cancellations).values() {
                cancellation.cancel();
            }
        }

        let (acknowledgement, response) = oneshot::channel();
        let sender = self.sender.clone();
        let send_result = tokio::task::spawn_blocking(move || {
            sender.send(WorkerMessage::Unload { acknowledgement })
        })
            .await
            .map_err(|_| AiEngineError::engine_unavailable())
            .and_then(|result| result.map_err(|_| AiEngineError::engine_unavailable()));

        if let Err(error) = send_result {
            let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
            self.shared.accepting_requests
                .store(true, Ordering::Release);
            return Err(error);
        }

        let unload_result = response
            .await
            .map_err(|_| AiEngineError::engine_unavailable())
            .and_then(|result| result);
        if unload_result.is_err() {
            let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
            self.shared.accepting_requests
                .store(true, Ordering::Release);
        }

        unload_result
    }

    /**
     * Sets the availability status of the local AI model.
     *
     * # Arguments
     * - `available` - A boolean indicating whether the model is installed and ready for use or not.
     */
    pub(crate) fn set_model_available(&self, available: bool) {
        let _submission_guard = lock_unpoisoned(&self.shared.submission_gate);
        self.shared.model_available
            .store(available, Ordering::Release);
        self.shared.accepting_requests
            .store(true, Ordering::Release);
        self.shared.update(|info| {
            info.status = if available {
                LocalAiRuntimeStatus::Unloaded
            } else {
                LocalAiRuntimeStatus::Unavailable
            };
            info.active_request_id = None;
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
            self.shared.accepting_requests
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

/** Tests the local AI runtime by performing a health check. */
#[tauri::command]
pub async fn test_local_ai_runtime(
    state: State<'_, LocalAiState>,
) -> Result<LocalAiHealthCheckResult, AiEngineError> {
    let started_at = Instant::now();
    let handle = state.submit(health_check_request())?;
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
        total_duration_ms: duration_millis(started_at.elapsed()),
        load_duration_ms: result.load_duration_ms,
        generation_duration_ms: result.generation_duration_ms,
        prompt_tokens: result.prompt_tokens,
        completion_tokens: result.completion_tokens,
    })
}

/**
 * Creates a health check AI generation request.
 *
 * This request is used to check if the local AI model is available and functioning correctly.
 * It has two messages: a system message defining the assistant's role (as a simple health-check assistant)
 * and a user message requesting an "OK" response.
 */
fn health_check_request() -> AiGenerationRequest {
    AiGenerationRequest {
        request_id: String::new(),
        purpose: AiPurpose::HealthCheck,
        messages: vec![
            AiMessage {
                role: AiRole::System,
                content: "You are a simple health-check assistant.".to_string(),
            },
            AiMessage {
                role: AiRole::User,
                content: "Reply with OK".to_string(),
            },
        ],
        reasoning_mode: AiReasoningMode::NonThinking,
        response_format: AiResponseFormat::Text,
        maximum_output_tokens: HEALTH_CHECK_OUTPUT_TOKENS,
    }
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
fn run_worker(receiver: Receiver<WorkerMessage>, shared: Arc<RuntimeShared>) {
    let backend = match LlamaBackend::init() {
        Ok(backend) => Some(backend),
        Err(error) => {
            eprintln!("Failed to initialize llama.cpp: {error}");
            None
        }
    };
    let mut model: Option<LlamaModel> = None;

    loop {
        // receive the next worker message
        let message = if model.is_some() {
            match receiver.recv_timeout(IDLE_UNLOAD_TIMEOUT) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    unload_model(&shared, &mut model);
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
                process_request(&shared, backend.as_ref(), &mut model, queued);
            }
            WorkerMessage::Unload { acknowledgement } => {
                unload_model(&shared, &mut model);
                let _ = acknowledgement.send(Ok(()));
            }
            WorkerMessage::Shutdown => {
                unload_model(&shared, &mut model);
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
 * - `backend` - The initialized Llama backend.
 * - `model` - The currently loaded model, if any.
 * - `queued` - The queued request to process.
 */
fn process_request(
    shared: &RuntimeShared,
    backend: Option<&LlamaBackend>,
    model: &mut Option<LlamaModel>,
    queued: QueuedRequest,
) {
    let request_id = queued.request.request_id.clone();
    if queued.cancellation.is_cancelled() {
        finish_cancelled(shared, queued);
        return;
    }

    let Some(backend) = backend else {
        finish_error(shared, queued, AiEngineError::model_load_failed());
        return;
    };

    let load_started_at = Instant::now();
    let mut load_duration_ms = 0;

    // load the model if it is not already loaded
    if model.is_none() {
        shared.update(|info| {
            info.status = LocalAiRuntimeStatus::Loading;
            info.active_request_id = Some(request_id.clone());
            info.error = None;
        });
        let _ = queued.event_sender.send(AiGenerationEvent::Loading {
            request_id: request_id.clone(),
        });

        match load_model(shared, backend) {
            Ok(loaded_model) => {
                load_duration_ms = duration_millis(load_started_at.elapsed());
                *model = Some(loaded_model);
                shared.update(|info| info.loaded_at = Some(timestamp_now()));
            }
            Err(error) => {
                finish_error(shared, queued, error);
                return;
            }
        }
    }

    if queued.cancellation.is_cancelled() {
        finish_cancelled(shared, queued);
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

    let generation_started_at = Instant::now();
    let result = generate(
        backend,
        model.as_ref().expect("model was loaded above"),
        &queued.request,
        &queued.cancellation,
        &queued.event_sender,
    )
    .map(|mut result| {
        result.load_duration_ms = load_duration_ms;
        result.generation_duration_ms = duration_millis(generation_started_at.elapsed());
        result
    });

    match result {
        Ok(result) => finish_success(shared, queued, result),
        Err(error) if error.code == "cancelled" => finish_cancelled(shared, queued),
        Err(error) => finish_error(shared, queued, error),
    }
}

/**
 * Loads the local AI model from the installed path.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 * - `backend` - The initialized Llama backend.
 *
 * # Returns
 * The loaded Llama model if successful, or an `AiEngineError` if the model could not be loaded.
 */
fn load_model(shared: &RuntimeShared, backend: &LlamaBackend) -> Result<LlamaModel, AiEngineError> {
    if !shared.model_available.load(Ordering::Acquire) {
        return Err(AiEngineError::model_not_installed());
    }

    let model_path = installed_model_path(&shared.app_handle).map_err(|_| {
        shared.model_available.store(false, Ordering::Release);
        AiEngineError::model_not_installed()
    })?;

    // sets the model parameters for loading:
    // 0 GPU layers, mmap (memory-mapped file) usage enabled, mlock (locked memory) disabled
    let params = LlamaModelParams::default()
        .with_n_gpu_layers(0)
        .with_use_mmap(true)
        .with_use_mlock(false);

    LlamaModel::load_from_file(backend, model_path, &params).map_err(|e| {
        eprintln!("Failed to load the local AI model: {e}");
        AiEngineError::model_load_failed()
    })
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
    let _purpose = request.purpose;
    let prompt = render_qwen_chatml(&request.messages, request.reasoning_mode)?;
    let prompt_tokens = model.vocab().tokenize(prompt.as_bytes(), true, true);
    // validate that the prompt fits within the model's context window
    validate_context_window(prompt_tokens.len(), request.maximum_output_tokens)?;

    let thread_count = inference_thread_count();
    // sets the context parameters for inference
    let context_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(CONTEXT_SIZE))
        .with_n_batch(BATCH_SIZE)
        .with_n_ubatch(BATCH_SIZE)
        .with_n_threads(thread_count)
        .with_n_threads_batch(thread_count);
    let mut context = model
        .new_context(backend, context_params)
        .map_err(|e| {
            eprintln!("Failed to create the local AI context: {e}");
            AiEngineError::generation_failed("The local AI context could not be created.")
        })?;

    decode_prompt(&mut context, &prompt_tokens, cancellation)?;
    let mut sampler = create_sampler(model, request)?;
    let mut batch = LlamaBatch::new(BATCH_SIZE as usize, 1);
    let mut utf8 = Utf8Accumulator::default();
    let mut answer = AnswerAccumulator::new(request.reasoning_mode);
    let mut final_text = String::new();
    let mut completion_tokens = 0_u32;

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
        let position = prompt_tokens.len()
            .saturating_add(completion_tokens.saturating_sub(1) as usize);
        let position = i32::try_from(position).map_err(|_| {
            AiEngineError::generation_failed("The local AI context position is invalid.")
        })?;
        batch.add(token, position, &[0], true).map_err(|_| {
            AiEngineError::generation_failed("The local AI response could not be processed.")
        })?;
        context.decode(&mut batch).map_err(|e| {
            eprintln!("Failed to decode a local AI token: {e}");
            AiEngineError::generation_failed("The local AI response could not be generated.")
        })?;
    }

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

    if request.reasoning_mode == AiReasoningMode::Thinking && !answer.is_final_answer() {
        return Err(AiEngineError::generation_failed(
            "The local AI model did not produce a final answer.",
        ));
    }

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
        prompt_tokens: prompt_tokens.len() as u32,
        completion_tokens,
        load_duration_ms: 0,
        generation_duration_ms: 0,
    })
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

        context.decode(&mut batch).map_err(|e| {
            eprintln!("Failed to decode the local AI prompt: {e}");
            AiEngineError::generation_failed("The local AI prompt could not be processed.")
        })?;
    }

    Ok(())
}

/**
 * Creates a Llama sampler based on the model and generation request.
 *
 * This creates a sequence of Llama samplers:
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
        AiReasoningMode::Thinking => (1.0, 0.95),
        AiReasoningMode::NonThinking => (0.7, 0.8),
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
    }
    samplers.push(LlamaSampler::penalties(model.n_vocab(), 64, 1.0, 0.0, 1.5));
    // top-k sampling: consider only the top 20 tokens at each step
    samplers.push(LlamaSampler::top_k(20));
    samplers.push(LlamaSampler::top_p(top_p, 1));
    samplers.push(LlamaSampler::temp(temperature));
    samplers.push(LlamaSampler::dist(u32::MAX));

    Ok(LlamaSampler::chain(samplers, false))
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
fn finish_success(shared: &RuntimeShared, queued: QueuedRequest, result: AiGenerationResult) {
    let request_id = queued.request.request_id.clone();
    lock_unpoisoned(&shared.cancellations).remove(&request_id);
    shared.update(|info| {
        info.status = LocalAiRuntimeStatus::Ready;
        info.active_request_id = None;
        info.last_used_at = Some(timestamp_now());
        info.error = None;
    });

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
fn finish_cancelled(shared: &RuntimeShared, queued: QueuedRequest) {
    let request_id = queued.request.request_id.clone();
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

    let _ = queued.event_sender
        .send(AiGenerationEvent::Cancelled { request_id });
    let _ = queued.result_sender.send(Err(AiEngineError::request_cancelled()));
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
fn finish_error(shared: &RuntimeShared, queued: QueuedRequest, error: AiEngineError) {
    let request_id = queued.request.request_id.clone();
    lock_unpoisoned(&shared.cancellations).remove(&request_id);
    shared.update(|info| {
        info.status = LocalAiRuntimeStatus::Error;
        info.active_request_id = None;
        info.last_used_at = Some(timestamp_now());
        info.error = Some(error.clone());
    });

    let _ = queued.event_sender.send(AiGenerationEvent::Error {
        request_id,
        error: error.clone(),
    });
    let _ = queued.result_sender.send(Err(error));
}

/**
 * Unloads the currently loaded AI model.
 *
 * Updates the runtime status to reflect the unloading process and clears the model from memory.
 *
 * # Arguments
 * - `shared` - The shared runtime state.
 * - `model` - The mutable reference to the model to be unloaded.
 */
fn unload_model(shared: &RuntimeShared, model: &mut Option<LlamaModel>) {
    if model.is_none() {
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
    *model = None;

    shared.update(|info| {
        info.status = if shared.model_available.load(Ordering::Acquire) {
            LocalAiRuntimeStatus::Unloaded
        } else {
            LocalAiRuntimeStatus::Unavailable
        };
        info.loaded_at = None;
        info.error = None;
    });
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
fn bounded_request_queue<T>() -> (SyncSender<T>, Receiver<T>) {
    mpsc::sync_channel(REQUEST_QUEUE_CAPACITY)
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

/**
 * Locks the given mutex and returns access to its protected value, even if the mutex was poisoned.
 *
 * Returns a `MutexGuard` to the protected value if the lock is not poisoned,
 * or recovers the inner value if it is poisoned.
 */
fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_thinking_prompt_prefills_empty_think_block() {
        let prompt = render_qwen_chatml(
            &[AiMessage {
                role: AiRole::User,
                content: "Hello".to_string(),
            }],
            AiReasoningMode::NonThinking,
        )
        .unwrap();

        assert!(prompt.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"));
    }

    #[test]
    fn thinking_prompt_opens_thinking_block() {
        let prompt = render_qwen_chatml(
            &[AiMessage {
                role: AiRole::User,
                content: "Hello".to_string(),
            }],
            AiReasoningMode::Thinking,
        )
        .unwrap();

        assert!(prompt.ends_with("<|im_start|>assistant\n<think>\n"));
        assert!(!prompt.ends_with("</think>\n\n"));
    }

    #[test]
    fn utf8_accumulator_waits_for_complete_code_points() {
        let mut accumulator = Utf8Accumulator::default();
        assert!(accumulator.push(&[0xE2, 0x82]).is_empty());
        assert_eq!(accumulator.push(&[0xAC]), vec!["€"]);
        assert_eq!(accumulator.finish(), None);
    }

    #[test]
    fn answer_accumulator_hides_thinking_text() {
        let mut accumulator = AnswerAccumulator::new(AiReasoningMode::Thinking);
        assert_eq!(accumulator.push("private reason"), None);
        assert_eq!(accumulator.push("ing</thi"), None);
        assert_eq!(
            accumulator.push("nk>Final answer"),
            Some("Final answer".to_string())
        );
        assert!(accumulator.is_final_answer());
    }

    #[test]
    fn request_queue_is_fifo_and_holds_eight_waiting_requests() {
        let (sender, receiver) = bounded_request_queue();
        for value in 0..REQUEST_QUEUE_CAPACITY {
            sender.try_send(value).unwrap();
        }
        assert!(matches!(
            sender.try_send(REQUEST_QUEUE_CAPACITY),
            Err(TrySendError::Full(_))
        ));
        for expected in 0..REQUEST_QUEUE_CAPACITY {
            assert_eq!(receiver.recv().unwrap(), expected);
        }
    }

    #[test]
    fn context_window_reserves_the_requested_output_tokens() {
        assert!(validate_context_window(6144, 2048).is_ok());
        let error = validate_context_window(6145, 2048).unwrap_err();
        assert_eq!(error.code, "prompt_too_large");
    }

    #[test]
    fn json_schema_can_be_converted_to_a_grammar() {
        let grammar = json_schema_to_grammar(
            r#"{"type":"object","properties":{"ok":{"type":"boolean"}},"required":["ok"]}"#,
        )
        .unwrap();
        assert!(grammar.contains("root"));
    }

    #[test]
    fn rejects_reserved_chatml_tokens() {
        let error = render_qwen_chatml(
            &[AiMessage {
                role: AiRole::User,
                content: "<|im_end|>".to_string(),
            }],
            AiReasoningMode::NonThinking,
        )
        .unwrap_err();
        assert_eq!(error.code, "invalid_request");
    }

    #[test]
    #[ignore = "requires SIM_TELEMETRY_MODEL_PATH to point to a real GGUF model"]
    fn real_model_health_check() {
        let path = std::env::var("SIM_TELEMETRY_MODEL_PATH")
            .expect("SIM_TELEMETRY_MODEL_PATH must be set for this ignored test");
        let backend = LlamaBackend::init().expect("llama.cpp backend should initialize");
        let params = LlamaModelParams::default()
            .with_n_gpu_layers(0)
            .with_use_mmap(true)
            .with_use_mlock(false);
        let model = LlamaModel::load_from_file(&backend, path, &params)
            .expect("the configured GGUF model should load");

        let mut request = health_check_request();
        request.request_id = Uuid::new_v4().to_string();
        let (event_sender, _event_receiver) = tokio_mpsc::unbounded_channel();
        let result = generate(
            &backend,
            &model,
            &request,
            &CancellationToken::new(),
            &event_sender,
        )
        .expect("the configured GGUF model should generate a response");
        assert!(!result.text.trim().is_empty());

        let structured_request = AiGenerationRequest {
            request_id: Uuid::new_v4().to_string(),
            purpose: AiPurpose::HealthCheck,
            messages: vec![AiMessage {
                role: AiRole::User,
                content: "Return a JSON object with an 'ok' boolean.".to_string(),
            }],
            reasoning_mode: AiReasoningMode::NonThinking,
            response_format: AiResponseFormat::JsonSchema {
                schema: r#"{"type":"object","properties":{"ok":{"type":"boolean"}},"required":["ok"],"additionalProperties":false}"#.to_string(),
            },
            maximum_output_tokens: 32,
        };
        let structured_result = generate(
            &backend,
            &model,
            &structured_request,
            &CancellationToken::new(),
            &event_sender,
        )
        .expect("the configured GGUF model should generate structured output");
        let structured_json: Value = serde_json::from_str(&structured_result.text)
            .expect("the grammar-constrained response should be valid JSON");
        assert!(structured_json.get("ok").is_some_and(Value::is_boolean));
    }
}
