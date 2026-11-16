use rusqlite::Connection;
use serde_json::json;
use std::{
    collections::VecDeque,
    path::Path,
    sync::{atomic::AtomicUsize, Arc, Condvar},
};

use super::prompts::*;
use super::*;
use crate::analysis::{run_session_ai_analysis_with_dependencies, SessionAiAnalysisJob};
use crate::local_model::model_catalog;
use crate::query::session_ai::{get_session_ai_analysis_by_id, save_pending_session_ai_analysis};
use crate::query::sessions::{get_session_by_id, save_session};
use crate::query::test_support::{database_with_connection, make_session, make_training_plan};
use crate::query::training::{
    get_training_plan_ai_enhancement_by_id, save_generated_training_plan,
    save_pending_training_plan_ai_enhancement,
};
use crate::structs::{
    AppState, SessionAiAnalysisStatus, TrainingPlanAiOutput, TrainingPlanAiStatus,
    TrainingPlanAiWeekEnhancement, TrainingPlanAiWorkoutEnhancement,
};
use crate::training::{
    cancel_training_plan_with_ai, run_training_plan_ai_enhancement_with_dependencies,
    TrainingPlanAiJob,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(2);
const TEST_MODEL_ID: &str = "test-model";
const TEST_MODEL_REVISION: &str = "test-revision";
const TEST_MODEL_SHA256: &str = "test-sha256";
const TEST_MODEL_QUANTIZATION: &str = "Q4_K_M";

fn test_model_provenance() -> ModelProvenance {
    ModelProvenance {
        model_id: TEST_MODEL_ID.to_string(),
        model_revision: TEST_MODEL_REVISION.to_string(),
        model_sha256: TEST_MODEL_SHA256.to_string(),
        quantization: TEST_MODEL_QUANTIZATION.to_string(),
    }
}

fn selected_test_model() -> SelectedModelIdentity {
    SelectedModelIdentity {
        model_id: TEST_MODEL_ID.to_string(),
        model_revision: TEST_MODEL_REVISION.to_string(),
        model_sha256: TEST_MODEL_SHA256.to_string(),
        quantization: TEST_MODEL_QUANTIZATION.to_string(),
        model_path: PathBuf::from("mock-model.gguf"),
    }
}

#[derive(Clone)]
pub(crate) enum MockAction {
    Succeed(Vec<String>),
    Fail(AiEngineError),
    Block(Vec<String>),
    WaitForCancellation,
}

#[derive(Default)]
struct MockBackendState {
    load_results: VecDeque<Result<(), AiEngineError>>,
    actions: VecDeque<MockAction>,
    load_calls: usize,
    loaded_model_paths: Vec<PathBuf>,
    lifecycle_events: Vec<String>,
    loaded_model_count: usize,
    maximum_loaded_model_count: usize,
    generation_order: Vec<String>,
    unload_calls: usize,
    active_generations: usize,
    maximum_active_generations: usize,
    release_permits: usize,
    unloaded_while_generating: bool,
    requests: Vec<MockRequestSnapshot>,
}

#[derive(Debug, Clone)]
pub(crate) struct MockRequestSnapshot {
    pub contract_version: &'static str,
    pub thinking: bool,
    pub structured: bool,
    pub maximum_output_tokens: u32,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone)]
struct MockBackendSnapshot {
    load_calls: usize,
    loaded_model_paths: Vec<PathBuf>,
    lifecycle_events: Vec<String>,
    maximum_loaded_model_count: usize,
    generation_order: Vec<String>,
    unload_calls: usize,
    maximum_active_generations: usize,
    unloaded_while_generating: bool,
}

#[derive(Default)]
pub(crate) struct MockBackendControl {
    state: Mutex<MockBackendState>,
    changed: Condvar,
}

impl MockBackendControl {
    /** Creates a new `MockBackendControl` with the specified scripted load results and actions. */
    pub(crate) fn scripted(
        load_results: impl IntoIterator<Item = Result<(), AiEngineError>>,
        actions: impl IntoIterator<Item = MockAction>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(MockBackendState {
                load_results: load_results.into_iter().collect(),
                actions: actions.into_iter().collect(),
                ..MockBackendState::default()
            }),
            changed: Condvar::new(),
        })
    }

    /** Returns a snapshot of the current mock backend state. */
    fn snapshot(&self) -> MockBackendSnapshot {
        let state = lock_unpoisoned(&self.state);
        MockBackendSnapshot {
            load_calls: state.load_calls,
            loaded_model_paths: state.loaded_model_paths.clone(),
            lifecycle_events: state.lifecycle_events.clone(),
            maximum_loaded_model_count: state.maximum_loaded_model_count,
            generation_order: state.generation_order.clone(),
            unload_calls: state.unload_calls,
            maximum_active_generations: state.maximum_active_generations,
            unloaded_while_generating: state.unloaded_while_generating,
        }
    }

    /** Releases one permit for active generations and notifies waiting threads. */
    fn release_one(&self) {
        let mut state = lock_unpoisoned(&self.state);
        state.release_permits += 1;
        self.changed.notify_all();
    }

    /** Wakes all threads waiting on the condition variable. */
    pub(crate) fn wake(&self) {
        self.changed.notify_all();
    }

    /** Waits until the number of generations reaches the expected count. */
    pub(crate) fn wait_for_generation_count(&self, expected: usize) {
        self.wait_until(|state| state.generation_order.len() >= expected);
    }

    /** Returns a snapshot of the current mock backend requests. */
    pub(crate) fn requests(&self) -> Vec<MockRequestSnapshot> {
        lock_unpoisoned(&self.state).requests.clone()
    }

    /** Waits until the number of unload calls reaches the expected count. */
    fn wait_for_unload_count(&self, expected: usize) {
        self.wait_until(|state| state.unload_calls >= expected);
    }

    /** Waits until the given predicate is satisfied or the timeout is reached. */
    fn wait_until(&self, predicate: impl Fn(&MockBackendState) -> bool) {
        let deadline = Instant::now() + TEST_TIMEOUT;
        let mut state = lock_unpoisoned(&self.state);
        while !predicate(&state) {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "mock backend did not reach the expected state"
            );
            let (next_state, wait_result) = self
                .changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = next_state;
            assert!(
                !wait_result.timed_out() || predicate(&state),
                "mock backend did not reach the expected state"
            );
        }
    }
}

struct MockInferenceBackend {
    control: Arc<MockBackendControl>,
    model_loaded: bool,
}

impl MockInferenceBackend {
    fn new(control: Arc<MockBackendControl>) -> Self {
        Self {
            control,
            model_loaded: false,
        }
    }

    /** Creates a successful generation result and sends text delta events. */
    fn successful_result(
        request: &AiGenerationRequest,
        deltas: Vec<String>,
        event_sender: &tokio_mpsc::UnboundedSender<AiGenerationEvent>,
    ) -> AiGenerationResult {
        let mut text = String::new();
        for delta in deltas {
            text.push_str(&delta);
            let _ = event_sender.send(AiGenerationEvent::TextDelta {
                request_id: request.request_id.clone(),
                text: delta,
            });
        }
        let completion_tokens = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);

        AiGenerationResult {
            completion_tokens,
            text,
            model_provenance: request
                .execution
                .as_ref()
                .expect("test request should be bound")
                .expected_model
                .clone(),
            prompt_version: request.contract.version.to_string(),
            reasoning_mode: request.reasoning_mode,
            sampling_seed: request
                .execution
                .as_ref()
                .and_then(|execution| execution.sampling_seed),
            total_duration_ms: 0,
            load_duration_ms: 0,
            prompt_evaluation_duration_ms: 1,
            generation_duration_ms: 1,
            prompt_tokens: 1,
            tokens_per_second: f64::from(completion_tokens) * 1_000.0,
            compute_backend: LocalAiComputeBackend::Cpu,
            compute_device: None,
            cold_start: false,
        }
    }
}

impl InferenceBackend for MockInferenceBackend {
    fn is_model_loaded(&self) -> bool {
        self.model_loaded
    }

    /** Loads the model from the specified path. */
    fn load_model(&mut self, model_path: &Path) -> Result<(), AiEngineError> {
        let result = {
            let mut state = lock_unpoisoned(&self.control.state);
            state.load_calls += 1;
            let result = state.load_results.pop_front().unwrap_or(Ok(()));
            if result.is_ok() {
                state.loaded_model_paths.push(model_path.to_path_buf());
                state
                    .lifecycle_events
                    .push(format!("load:{}", model_path.display()));
                state.loaded_model_count += 1;
                state.maximum_loaded_model_count = state
                    .maximum_loaded_model_count
                    .max(state.loaded_model_count);
            }
            self.control.changed.notify_all();
            result
        };

        if result.is_ok() {
            self.model_loaded = true;
        }

        result
    }

    /** Generates AI output based on the given request. */
    fn generate(
        &mut self,
        request: &AiGenerationRequest,
        cancellation: &CancellationToken,
        event_sender: &tokio_mpsc::UnboundedSender<AiGenerationEvent>,
    ) -> Result<AiGenerationResult, AiEngineError> {
        let label = request
            .messages
            .first()
            .map(|message| message.content.clone())
            .unwrap_or_default();
        let action = {
            let mut state = lock_unpoisoned(&self.control.state);
            state.generation_order.push(label.clone());
            state.requests.push(MockRequestSnapshot {
                contract_version: request.contract.version,
                thinking: request.reasoning_mode == AiReasoningMode::Thinking,
                structured: matches!(
                    &request.response_format,
                    AiResponseFormat::JsonSchema { .. }
                ),
                maximum_output_tokens: request.maximum_output_tokens,
                messages: request
                    .messages
                    .iter()
                    .map(|message| message.content.clone())
                    .collect(),
            });
            state.active_generations += 1;
            state.maximum_active_generations = state
                .maximum_active_generations
                .max(state.active_generations);
            let action = state
                .actions
                .pop_front()
                .unwrap_or_else(|| MockAction::Succeed(vec![label]));
            self.control.changed.notify_all();
            action
        };

        let result = match action {
            MockAction::Succeed(deltas) => {
                if cancellation.is_cancelled() {
                    Err(AiEngineError::request_cancelled())
                } else {
                    Ok(Self::successful_result(request, deltas, event_sender))
                }
            }
            MockAction::Fail(error) => Err(error),
            MockAction::Block(deltas) => {
                let mut state = lock_unpoisoned(&self.control.state);
                while state.release_permits == 0 && !cancellation.is_cancelled() {
                    let (next_state, _) = self
                        .control
                        .changed
                        .wait_timeout(state, Duration::from_millis(10))
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    state = next_state;
                }
                if state.release_permits > 0 {
                    state.release_permits -= 1;
                }
                drop(state);

                if cancellation.is_cancelled() {
                    Err(AiEngineError::request_cancelled())
                } else {
                    Ok(Self::successful_result(request, deltas, event_sender))
                }
            }
            MockAction::WaitForCancellation => {
                let mut state = lock_unpoisoned(&self.control.state);
                while !cancellation.is_cancelled() {
                    let (next_state, _) = self
                        .control
                        .changed
                        .wait_timeout(state, Duration::from_millis(10))
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    state = next_state;
                }
                drop(state);
                Err(AiEngineError::request_cancelled())
            }
        };

        let mut state = lock_unpoisoned(&self.control.state);
        state.active_generations = state.active_generations.saturating_sub(1);
        self.control.changed.notify_all();
        result
    }

    /** Unloads the currently loaded model and updates the mock backend state. */
    fn unload_model(&mut self) {
        let mut state = lock_unpoisoned(&self.control.state);
        state.unloaded_while_generating |= state.active_generations > 0;
        state.unload_calls += 1;
        state.lifecycle_events.push("unload".to_string());
        state.loaded_model_count = state.loaded_model_count.saturating_sub(1);
        self.model_loaded = false;
        self.control.changed.notify_all();
    }
}

struct TestRuntime {
    runtime: LocalAiState,
    statuses: Arc<Mutex<Vec<LocalAiRuntimeInfo>>>,
}

/** Creates a new test runtime with the specified mock backend control, model availability, and runtime configuration. */
fn test_runtime(
    control: Arc<MockBackendControl>,
    model_available: bool,
    config: LocalAiRuntimeConfig,
) -> TestRuntime {
    let model_identity_resolver: ModelIdentityResolver = if model_available {
        Arc::new(|| Ok(selected_test_model()))
    } else {
        Arc::new(|| Err(AiEngineError::model_not_installed()))
    };

    test_runtime_with_resolver(
        control,
        model_identity_resolver,
        test_model_provenance(),
        config,
    )
}

/** Creates a new test runtime with the specified given initial model identity. */
fn test_runtime_with_resolver(
    control: Arc<MockBackendControl>,
    model_identity_resolver: ModelIdentityResolver,
    initial_model_provenance: ModelProvenance,
    config: LocalAiRuntimeConfig,
) -> TestRuntime {
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let emitted_statuses = Arc::clone(&statuses);
    let status_emitter: RuntimeStatusEmitter = Arc::new(move |status| {
        lock_unpoisoned(&emitted_statuses).push(status.clone());
    });

    let backend_factory: InferenceBackendFactory = Box::new(move |_| {
        Ok(Box::new(MockInferenceBackend::new(control)) as Box<dyn InferenceBackend>)
    });

    let runtime = LocalAiState::new_with_dependencies_for_model(
        model_identity_resolver,
        status_emitter,
        backend_factory,
        config,
        initial_model_provenance,
    )
    .expect("test runtime should start");

    TestRuntime { runtime, statuses }
}

/** Creates a test runtime configuration with the specified queue capacity and idle unload timeout. */
fn test_config(queue_capacity: usize, idle_unload_timeout: Duration) -> LocalAiRuntimeConfig {
    LocalAiRuntimeConfig {
        request_queue_capacity: queue_capacity,
        idle_unload_timeout,
    }
}

/**
 * Creates a test runtime for chat workflows with the specified mock actions.
 * Returns a tuple containing the local AI state and the mock backend control.
 */
pub(crate) fn chat_test_runtime(
    actions: impl IntoIterator<Item = MockAction>,
) -> (LocalAiState, Arc<MockBackendControl>) {
    let control = MockBackendControl::scripted([Ok(())], actions);
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, Duration::from_secs(60)),
    );

    (test.runtime, control)
}

/** Creates a new AI generation request with the specified label. */
fn request(label: &str) -> AiGenerationRequest {
    AiGenerationRequest {
        request_id: String::new(),
        contract: AiPromptContract {
            purpose: AiPurpose::HealthCheck,
            version: HEALTH_CHECK_PROMPT_VERSION,
        },
        execution: None,
        messages: vec![AiMessage {
            role: AiRole::User,
            content: label.to_string(),
        }],
        reasoning_mode: AiReasoningMode::NonThinking,
        response_format: AiResponseFormat::Text,
        maximum_output_tokens: 32,
    }
    .bind(test_model_provenance(), None)
}

/** Creates a new backend device with the specified properties. */
fn backend_device(
    index: usize,
    backend: &str,
    device_type: LlamaBackendDeviceType,
    memory_free: usize,
    description: &str,
) -> LlamaBackendDevice {
    LlamaBackendDevice {
        index,
        name: format!("{backend}{index}"),
        description: description.to_string(),
        backend: backend.to_string(),
        memory_total: memory_free.saturating_mul(2),
        memory_free,
        device_type,
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn accelerator_selection_prefers_discrete_vulkan_then_memory_then_index() {
    let devices = vec![
        backend_device(
            0,
            "Vulkan",
            LlamaBackendDeviceType::IntegratedGpu,
            16000,
            "Integrated",
        ),
        backend_device(2, "Vulkan", LlamaBackendDeviceType::Gpu, 8000, "Discrete 2"),
        backend_device(1, "Vulkan", LlamaBackendDeviceType::Gpu, 8000, "Discrete 1"),
        backend_device(
            3,
            "CUDA",
            LlamaBackendDeviceType::Gpu,
            32000,
            "Unsupported backend",
        ),
    ];

    let selected = select_accelerator(&devices).unwrap();
    assert_eq!(selected.backend, LocalAiComputeBackend::Vulkan);
    assert_eq!(selected.device_index, 1);
    assert_eq!(selected.device_name, "Discrete 1");
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn accelerator_selection_accepts_metal_on_apple_silicon() {
    let devices = vec![backend_device(
        0,
        "Metal",
        LlamaBackendDeviceType::IntegratedGpu,
        8000,
        "Apple GPU",
    )];

    let selected = select_accelerator(&devices).unwrap();
    assert_eq!(selected.backend, LocalAiComputeBackend::Metal);
    assert_eq!(selected.device_index, 0);
    assert_eq!(gpu_layer_count(Some(&selected)), u32::MAX);
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn test_accelerator() -> AcceleratorSelection {
    AcceleratorSelection {
        backend: LocalAiComputeBackend::Vulkan,
        device_index: 1,
        device_name: "Test GPU".to_string(),
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn accelerated_model_load_uses_full_gpu_path_without_cpu_fallback() {
    let accelerator = test_accelerator();
    let calls = Mutex::new(Vec::new());
    let probe_calls = AtomicUsize::new(0);

    let (_, selected, fallback_reason) = load_model_with_cpu_fallback(
        Some(&accelerator),
        |selection| {
            lock_unpoisoned(&calls).push(selection.is_some());
            Ok("gpu-model")
        },
        |_| {
            probe_calls.fetch_add(1, Ordering::Relaxed);
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(*lock_unpoisoned(&calls), vec![true]);
    assert_eq!(probe_calls.load(Ordering::Relaxed), 1);
    assert_eq!(selected.unwrap().device_name, "Test GPU");
    assert_eq!(fallback_reason, None);
    assert_eq!(gpu_layer_count(Some(&accelerator)), u32::MAX);
    assert_eq!(gpu_layer_count(None), 0);
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn gpu_model_load_failure_retries_once_on_cpu() {
    let accelerator = test_accelerator();
    let calls = Mutex::new(Vec::new());

    let (model, selected, fallback_reason) = load_model_with_cpu_fallback(
        Some(&accelerator),
        |selection| {
            let accelerated = selection.is_some();
            lock_unpoisoned(&calls).push(accelerated);
            if accelerated {
                Err("gpu model failure".to_string())
            } else {
                Ok("cpu-model")
            }
        },
        |_| panic!("a failed GPU model load must not be probed"),
    )
    .unwrap();

    assert_eq!(model, "cpu-model");
    assert_eq!(selected, None);
    assert_eq!(fallback_reason.as_deref(), Some("gpu model failure"));
    assert_eq!(*lock_unpoisoned(&calls), vec![true, false]);
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn gpu_probe_failure_discards_gpu_model_and_retries_on_cpu() {
    let accelerator = test_accelerator();
    let calls = Mutex::new(Vec::new());

    let (model, selected, fallback_reason) = load_model_with_cpu_fallback(
        Some(&accelerator),
        |selection| {
            lock_unpoisoned(&calls).push(selection.is_some());
            Ok(if selection.is_some() {
                "gpu-model"
            } else {
                "cpu-model"
            })
        },
        |_| Err("probe failure".to_string()),
    )
    .unwrap();

    assert_eq!(model, "cpu-model");
    assert_eq!(selected, None);
    assert_eq!(fallback_reason.as_deref(), Some("probe failure"));
    assert_eq!(*lock_unpoisoned(&calls), vec![true, false]);
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn cpu_load_failure_after_gpu_failure_returns_cpu_error() {
    let accelerator = test_accelerator();
    let error = load_model_with_cpu_fallback::<()>(
        Some(&accelerator),
        |selection| {
            Err(if selection.is_some() {
                "gpu failure".to_string()
            } else {
                "cpu failure".to_string()
            })
        },
        |_| Ok(()),
    )
    .unwrap_err();

    assert_eq!(error.0.as_deref(), Some("gpu failure"));
    assert_eq!(error.1, "cpu failure");
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn missing_gpu_device_uses_cpu_without_probing() {
    let calls = Mutex::new(Vec::new());
    let (model, selected, fallback_reason) = load_model_with_cpu_fallback(
        None,
        |selection| {
            lock_unpoisoned(&calls).push(selection.is_some());
            Ok("cpu-model")
        },
        |_| panic!("the CPU model must not be probed as a GPU context"),
    )
    .unwrap();

    assert_eq!(model, "cpu-model");
    assert_eq!(selected, None);
    assert_eq!(fallback_reason, None);
    assert_eq!(*lock_unpoisoned(&calls), vec![false]);
}

#[test]
fn hardware_acceleration_defaults_on_and_can_be_configured_before_start() {
    let control = MockBackendControl::scripted([Ok(())], []);
    let test = test_runtime(
        control,
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    assert!(test.runtime.runtime_info().hardware_acceleration_enabled);
    let configured = test.runtime.configure_hardware_acceleration(false).unwrap();
    assert!(!configured.hardware_acceleration_enabled);
    assert!(!test.runtime.runtime_info().hardware_acceleration_enabled);
    assert!(test.runtime.configure_hardware_acceleration(false).is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hardware_acceleration_cannot_change_after_a_request_is_accepted() {
    let control =
        MockBackendControl::scripted([Ok(())], [MockAction::Succeed(vec!["done".to_string()])]);
    let test = test_runtime(
        control,
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let handle = test.runtime.submit(request("start-runtime")).unwrap();
    let error = test
        .runtime
        .configure_hardware_acceleration(false)
        .unwrap_err();
    assert_eq!(error.code, "runtime_already_started");
    assert!(result(handle).await.is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn configured_acceleration_preference_is_passed_to_lazy_backend_factory() {
    let model_identity_resolver: ModelIdentityResolver = Arc::new(|| Ok(selected_test_model()));
    let status_emitter: RuntimeStatusEmitter = Arc::new(|_| {});
    let control =
        MockBackendControl::scripted([Ok(())], [MockAction::Succeed(vec!["done".to_string()])]);
    let received = Arc::new(Mutex::new(None));
    let received_by_factory = Arc::clone(&received);
    let backend_factory: InferenceBackendFactory = Box::new(move |enabled| {
        *lock_unpoisoned(&received_by_factory) = Some(enabled);
        Ok(Box::new(MockInferenceBackend::new(control)) as Box<dyn InferenceBackend>)
    });
    let runtime = LocalAiState::new_with_dependencies_for_model(
        model_identity_resolver,
        status_emitter,
        backend_factory,
        LocalAiRuntimeConfig::default(),
        test_model_provenance(),
    )
    .unwrap();

    runtime.configure_hardware_acceleration(false).unwrap();
    let handle = runtime.submit(request("cpu-only")).unwrap();
    assert!(result(handle).await.is_ok());
    assert_eq!(*lock_unpoisoned(&received), Some(false));
    assert_eq!(
        runtime.runtime_info().compute_backend,
        Some(LocalAiComputeBackend::Cpu)
    );
    assert_eq!(runtime.runtime_info().compute_device, None);

    let serialized = serde_json::to_value(runtime.runtime_info()).unwrap();
    assert_eq!(serialized["hardwareAccelerationEnabled"], false);
    assert_eq!(serialized["computeBackend"], "cpu");
    assert!(serialized["computeDevice"].is_null());
}

/** Creates a sample analysis prompt input for version 1. */
fn analysis_prompt_input() -> AnalysisPromptInputV1 {
    AnalysisPromptInputV1 {
        session: AnalysisSessionSummaryV1 {
            session_id: "session-123".to_string(),
            game_id: "acc".to_string(),
            layout_id: "spa".to_string(),
            car_id: "car-42".to_string(),
            session_type: "practice".to_string(),
            conditions: "dry".to_string(),
            lap_count: 12,
            valid_lap_count: 10,
            best_lap_time_ms: Some(142_500),
            average_lap_time_ms: Some(144_250.5),
            reference_lap_id: Some("lap-7".to_string()),
        },
        metrics: vec![crate::structs::AnalysisMetrics {
            metrics_type: "braking_consistency".to_string(),
            value: 82,
            raw_value: Some(0.82),
            unit: Some("score".to_string()),
            confidence: 0.95,
            sample_count: 10,
        }],
        feedback: vec![crate::structs::AnalysisFeedback {
            feedback_type: "late_braking".to_string(),
            message: "Brake earlier for the final chicane.".to_string(),
            corner: Some(18),
            severity: Some("medium".to_string()),
            confidence: 0.9,
            estimated_time_loss: Some(140),
            evidence: Some("Eight valid laps show the same braking pattern.".to_string()),
            supporting_lap_ids: vec!["lap-3".to_string(), "lap-7".to_string()],
            track_position_start: Some(0.94),
            track_position_end: Some(0.97),
        }],
    }
}

/** Creates a sample training plan prompt input for version 1. */
fn training_plan_prompt_input() -> TrainingPlanPromptInputV1 {
    TrainingPlanPromptInputV1 {
        focus_metric: TrainingFocusMetricV1 {
            metric_id: "braking_consistency".to_string(),
            score: 68,
            confidence: 0.88,
            trend: Some("improving".to_string()),
        },
        recent_strengths: vec!["Stable corner exits".to_string()],
        recent_weaknesses: vec!["Inconsistent brake release".to_string()],
        game_id: "acc".to_string(),
        track_name: Some("Spa-Francorchamps".to_string()),
        car_class: "GT3".to_string(),
        coaching_style: "concise".to_string(),
        intensity: "moderate".to_string(),
        deterministic_draft: TrainingPlanDraftV1 {
            plan_id: "plan-1".to_string(),
            current_name: "Braking block".to_string(),
            current_description: Some("Two-week consistency block".to_string()),
            weeks: vec![TrainingWeekDraftV1 {
                week_id: "week-1".to_string(),
                week_number: 1,
                current_name: "Release control".to_string(),
                current_description: Some("Build repeatability".to_string()),
                scheduled_start_date: "2026-11-02".to_string(),
                scheduled_end_date: "2026-11-08".to_string(),
                workouts: vec![TrainingWorkoutDraftV1 {
                    workout_id: "workout-1".to_string(),
                    order_number: 1,
                    current_name: "Threshold drill".to_string(),
                    current_description: Some("Repeat the braking zone".to_string()),
                    duration_minutes: 30,
                    layout_id: Some("spa".to_string()),
                }],
            }],
        },
    }
}

/**
 * Creates a sample training plan AI job.
 * Returns a tuple containing a database connection and the created `TrainingPlanAiJob`.
*/
fn training_plan_ai_job() -> (Arc<Mutex<Connection>>, TrainingPlanAiJob) {
    let connection = database_with_connection();
    let plan = make_training_plan("plan-1");
    let model = test_model_provenance();
    save_generated_training_plan(&connection, &plan, &[], &[]).unwrap();
    save_pending_training_plan_ai_enhancement(
        &connection,
        "plan-1",
        "generation-1",
        &model,
        TRAINING_PLAN_PROMPT_VERSION,
        AiReasoningMode::NonThinking.as_str(),
        None,
        "2026-10-30T12:00:00Z",
    )
    .unwrap();

    (
        Arc::new(Mutex::new(connection)),
        TrainingPlanAiJob {
            training_plan_id: "plan-1".to_string(),
            generation_id: "generation-1".to_string(),
            prompt_input: training_plan_prompt_input(),
            model_provenance: model,
        },
    )
}

/** Returns a valid training plan AI output as a JSON string. */
fn valid_training_plan_ai_output() -> String {
    serde_json::to_string(&TrainingPlanAiOutput {
        plan_name: "Personalized braking plan".to_string(),
        plan_description: "A plan based on recent braking consistency.".to_string(),
        weeks: vec![TrainingPlanAiWeekEnhancement {
            week_id: "week-1".to_string(),
            description: "Build repeatable brake release control.".to_string(),
            objective: "Complete repeatable braking phases.".to_string(),
            workouts: vec![TrainingPlanAiWorkoutEnhancement {
                workout_id: "workout-1".to_string(),
                instructions: "Repeat the same threshold braking reference.".to_string(),
                success_criteria: "Complete five clean repetitions.".to_string(),
            }],
        }],
    })
    .unwrap()
}

/**
 * Creates a sample session AI analysis job.
 * Returns a tuple containing a database connection and the created `SessionAiAnalysisJob`.
 */
fn session_ai_job() -> (Arc<Mutex<Connection>>, SessionAiAnalysisJob) {
    let mut connection = database_with_connection();
    let model = test_model_provenance();
    save_session(
        &mut connection,
        make_session("session-1", "2026-10-30T12:00:00Z"),
    )
    .unwrap();
    save_pending_session_ai_analysis(
        &connection,
        "session-1",
        "generation-1",
        &model,
        ANALYSIS_PROMPT_VERSION,
        AiReasoningMode::NonThinking.as_str(),
        None,
        "2026-10-30T12:00:00Z",
    )
    .unwrap();

    (
        Arc::new(Mutex::new(connection)),
        SessionAiAnalysisJob {
            session_id: "session-1".into(),
            generation_id: "generation-1".into(),
            prompt_input: analysis_prompt_input(),
            model_provenance: model,
        },
    )
}

/** Asserts that a session AI job failed without changing deterministic analysis state. */
fn assert_session_ai_failure(db_connection: &Arc<Mutex<Connection>>, expected_error_code: &str) {
    let conn = lock_unpoisoned(db_connection);
    let analysis = get_session_ai_analysis_by_id(&conn, "session-1")
        .unwrap()
        .unwrap();
    assert_eq!(analysis.status, SessionAiAnalysisStatus::Failed);
    assert_eq!(analysis.error.unwrap().code, expected_error_code);
    assert_eq!(
        get_session_by_id(&conn, "session-1")
            .unwrap()
            .analysis_status,
        "completed"
    );
}

/** Returns a valid session AI output as a JSON string. */
fn valid_session_ai_output() -> String {
    r#"{
        "session_summary":"A consistent dry practice session.",
        "main_strengths":[" Stable exits "],
        "main_weaknesses":["Late brake release"],
        "prioritized_actions":[
            {"priority":2,"action":"Review turn-in.","explanation":"It supports rotation."},
            {"priority":1,"action":"Release progressively.","explanation":"It improves balance."}
        ]
    }"#
    .to_string()
}

/**
 * Returns the JSON schema used in the given AI generation request if it uses a JSON schema format,
 * or panics if the request does not use a JSON schema format.
 */
fn request_schema(request: &AiGenerationRequest) -> &str {
    match &request.response_format {
        AiResponseFormat::JsonSchema { schema } => schema,
        AiResponseFormat::Text => panic!("request should use a JSON schema"),
    }
}

/** Returns the JSON value of the delimited JSON data in the given AI generation request. */
fn delimited_request_json(request: &AiGenerationRequest, start: &str, end: &str) -> Value {
    assert_eq!(request.messages.len(), 2);
    let content = &request.messages[1].content;
    let prefix = format!("{start}\n");
    let suffix = format!("\n{end}");
    let data = content
        .strip_prefix(&prefix)
        .and_then(|value| value.strip_suffix(&suffix))
        .expect("request data should be enclosed by the exact delimiters");
    assert!(!data.contains(start));
    assert!(!data.contains(end));
    serde_json::from_str(data).expect("delimited request data should be valid JSON")
}

/** Checks that the generation failed with a contract parse error. */
fn assert_contract_parse_error(error: AiEngineError) {
    assert_eq!(error.code, "generation_failed");
    assert!(error.retryable);
}

/** Submits a request to the runtime and expects it to fail, returning the error. */
fn submit_error(runtime: &LocalAiState, label: &str) -> AiEngineError {
    match runtime.submit(request(label)) {
        Ok(_) => panic!("request should have been rejected"),
        Err(error) => error,
    }
}

/** Waits for the result of the AI generation request, with a timeout. */
async fn result(handle: AiRequestHandle) -> Result<AiGenerationResult, AiEngineError> {
    tokio::time::timeout(TEST_TIMEOUT, handle.result())
        .await
        .expect("request result timed out")
}

/** Waits for the next event from the AI generation request, with a timeout. */
async fn next_event(handle: &mut AiRequestHandle) -> AiGenerationEvent {
    tokio::time::timeout(TEST_TIMEOUT, handle.event_receiver.recv())
        .await
        .expect("request event timed out")
        .expect("request event stream closed unexpectedly")
}

/** Waits for the AI generation request to be cancelled, panicking if it fails instead. */
async fn wait_for_cancelled_event(handle: &mut AiRequestHandle) {
    loop {
        match next_event(handle).await {
            AiGenerationEvent::Cancelled { .. } => return,
            AiGenerationEvent::Error { error, .. } => {
                panic!("request failed instead of being cancelled: {error}")
            }
            _ => {}
        }
    }
}

/** Waits for the runtime to reach the expected status, with a timeout. */
async fn wait_for_runtime_status(runtime: &LocalAiState, expected: LocalAiRuntimeStatus) {
    tokio::time::timeout(TEST_TIMEOUT, async {
        while runtime.runtime_info().status != expected {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("runtime status transition timed out");
}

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
fn prompt_contract_ids_are_exact_non_empty_and_unique() {
    let ids = [
        HEALTH_CHECK_PROMPT_VERSION,
        CHAT_PROMPT_VERSION,
        CHAT_TOOL_SELECTION_PROMPT_VERSION,
        CHAT_GROUNDED_PROMPT_VERSION,
        CHAT_THINKING_PROMPT_VERSION,
        CHAT_GROUNDED_THINKING_PROMPT_VERSION,
        ANALYSIS_PROMPT_VERSION,
        TRAINING_PLAN_PROMPT_VERSION,
    ];

    assert_eq!(
        ids,
        [
            "health_check.v1",
            "chat.v1",
            "chat_tool_selection.v1",
            "chat_grounded.v1",
            "chat_thinking.v1",
            "chat_grounded_thinking.v1",
            "analysis.v1",
            "training_plan.v1",
        ]
    );
    for (index, id) in ids.iter().enumerate() {
        assert!(!id.is_empty());
        assert!(!ids[..index].contains(id), "duplicate contract ID: {id}");
    }
}

#[test]
fn health_check_builder_preserves_the_existing_contract() {
    let request = build_health_check_request_v1();

    assert_eq!(request.contract.purpose, AiPurpose::HealthCheck);
    assert_eq!(request.contract.version, HEALTH_CHECK_PROMPT_VERSION);
    assert_eq!(request.reasoning_mode, AiReasoningMode::NonThinking);
    assert!(matches!(request.response_format, AiResponseFormat::Text));
    assert_eq!(request.maximum_output_tokens, 16);
    assert_eq!(request.messages.len(), 2);
    assert_eq!(request.messages[0].role, AiRole::System);
    assert_eq!(
        request.messages[0].content,
        "You are a simple health-check assistant."
    );
    assert_eq!(request.messages[1].role, AiRole::User);
    assert_eq!(request.messages[1].content, "Reply with OK");
}

#[test]
fn chat_builder_prepends_one_system_message_and_preserves_history_order() {
    let request = build_chat_request_v1(ChatPromptInputV1 {
        turns: vec![
            ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "How was my braking?".to_string(),
            },
            ChatTurnV1 {
                role: ChatTurnRoleV1::Assistant,
                content: "Please provide the session data.".to_string(),
            },
            ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "No session data is available.".to_string(),
            },
        ],
    });

    assert_eq!(request.contract.purpose, AiPurpose::Chat);
    assert_eq!(request.contract.version, CHAT_PROMPT_VERSION);
    assert_eq!(request.reasoning_mode, AiReasoningMode::NonThinking);
    assert!(matches!(request.response_format, AiResponseFormat::Text));
    assert_eq!(request.maximum_output_tokens, 1_024);
    assert_eq!(request.messages.len(), 4);
    assert_eq!(
        request
            .messages
            .iter()
            .filter(|message| message.role == AiRole::System)
            .count(),
        1
    );
    assert_eq!(request.messages[0].role, AiRole::System);
    assert!(request.messages[0]
        .content
        .contains("Never invent measurements"));
    assert!(request.messages[0].content.contains("arbitrary SQL"));
    assert!(request.messages[0].content.contains("no tool access"));
    assert!(request.messages[0]
        .content
        .contains("Return plain text only"));
    assert!(request.messages[0]
        .content
        .contains("Do not use Markdown formatting"));
    assert!(request.messages[0].content.contains("tool logs"));
    assert_eq!(request.messages[1].role, AiRole::User);
    assert_eq!(request.messages[1].content, "How was my braking?");
    assert_eq!(request.messages[2].role, AiRole::Assistant);
    assert_eq!(
        request.messages[2].content,
        "Please provide the session data."
    );
    assert_eq!(request.messages[3].role, AiRole::User);
    assert_eq!(request.messages[3].content, "No session data is available.");
}

#[test]
fn thinking_and_grounded_chat_builders_use_the_expected_reasoning_modes() {
    let turns = vec![ChatTurnV1 {
        role: ChatTurnRoleV1::User,
        content: "Compare my recent pace.".into(),
    }];
    let thinking = build_chat_thinking_request_v1(ChatPromptInputV1 {
        turns: turns.clone(),
    });
    assert_eq!(thinking.contract.version, CHAT_THINKING_PROMPT_VERSION);
    assert_eq!(thinking.reasoning_mode, AiReasoningMode::Thinking);
    assert_eq!(thinking.maximum_output_tokens, MAX_OUTPUT_TOKENS);
    assert!(matches!(thinking.response_format, AiResponseFormat::Text));

    let grounded_input = ChatGroundedPromptInputV1 {
        current_time_utc: "2026-11-02T12:00:00Z".into(),
        turns,
        tool_results: vec![ChatToolResult {
            tool_name: "calculate_session_lap_stats".into(),
            arguments: serde_json::json!({ "session_id": "session-1" }),
            result: serde_json::json!({ "ok": true, "data": { "best": 90_000 } }),
        }],
    };
    let standard = build_chat_grounded_request_v1(&grounded_input, false).unwrap();
    assert_eq!(standard.contract.version, CHAT_GROUNDED_PROMPT_VERSION);
    assert_eq!(standard.reasoning_mode, AiReasoningMode::NonThinking);
    assert_eq!(standard.maximum_output_tokens, 1_024);
    assert!(standard.messages[1]
        .content
        .contains("BEGIN_CHAT_GROUNDED_DATA_JSON"));
    assert!(standard.messages[1]
        .content
        .contains("2026-11-02T12:00:00Z"));
    assert!(standard.messages[0]
        .content
        .contains("Return plain text only"));
    assert!(standard.messages[0]
        .content
        .contains("When a tool retry succeeds"));
    assert!(standard.messages[0]
        .content
        .contains("internal error codes or logs"));
    assert!(standard.messages[0]
        .content
        .contains("session rows are only a newest-first sample"));
    assert!(standard.messages[0]
        .content
        .contains("Never blame the user for model-generated retrieval parameters"));

    let thinking_grounded = build_chat_grounded_request_v1(&grounded_input, true).unwrap();
    assert_eq!(
        thinking_grounded.contract.version,
        CHAT_GROUNDED_THINKING_PROMPT_VERSION
    );
    assert_eq!(thinking_grounded.reasoning_mode, AiReasoningMode::Thinking);
    assert_eq!(thinking_grounded.maximum_output_tokens, MAX_OUTPUT_TOKENS);
}

#[test]
fn tool_selection_contract_is_closed_structured_and_non_thinking() {
    let request = build_chat_tool_selection_request_v1(&ChatToolSelectionPromptInputV1 {
        current_time_utc: "2026-11-02T12:00:00Z".into(),
        turns: vec![ChatTurnV1 {
            role: ChatTurnRoleV1::User,
            content: "Show my latest sessions".into(),
        }],
        tool_results: vec![],
    })
    .unwrap();

    assert_eq!(request.contract.version, CHAT_TOOL_SELECTION_PROMPT_VERSION);
    assert_eq!(request.reasoning_mode, AiReasoningMode::NonThinking);
    assert!(request.messages[0]
        .content
        .contains("exact total_matching_sessions count"));
    assert!(request.messages[0]
        .content
        .contains("current UTC calendar date minus N calendar months"));
    assert!(request.messages[0]
        .content
        .contains("select respond for standalone small talk"));
    assert!(request.messages[0]
        .content
        .contains("regardless of the language used"));
    assert!(request.messages[0]
        .content
        .contains("Questions about the user's sessions, laps, performance, analyses, or training plans require"));
    assert!(request.messages[0]
        .content
        .contains("Do not select respond merely because a session or lap ID is absent"));
    assert!(request.messages[0]
        .content
        .contains("For a contextual reference such as 'that session'"));
    assert!(request.messages[0]
        .content
        .contains("Use calculate_session_lap_stats for questions about a session's fastest"));
    assert!(request.messages[0]
        .content
        .contains("Monday of the current UTC calendar week"));
    assert!(request.messages[0]
        .content
        .contains("YYYY-MM-DD format, never timestamps"));
    assert_eq!(
        request_schema(&request),
        CHAT_TOOL_SELECTION_OUTPUT_SCHEMA_V1
    );
    assert_eq!(
        parse_chat_tool_selection_output_v1(
            r#"{"action":"compare_sessions","session_ids":["a","b"]}"#
        )
        .unwrap(),
        ChatToolSelectionV1::CompareSessions {
            session_ids: vec!["a".into(), "b".into()]
        }
    );
    assert!(
        parse_chat_tool_selection_output_v1(r#"{"action":"respond","unsupported":"sql"}"#).is_err()
    );
    assert!(parse_chat_tool_selection_output_v1(
        r#"{"action":"list_sessions","start_date":"2026-01-01","end_date":"2026-01-02","limit":2,"sql":"SELECT *"}"#
    )
    .is_err());
    assert!(parse_chat_tool_selection_output_v1(
        r#"{"action":"compare_laps","lap_ids":["a","b"],"write":true}"#
    )
    .is_err());
}

#[test]
fn only_v2_chat_requests_use_greedy_structured_sampling() {
    let turns = vec![ChatTurnV1 {
        role: ChatTurnRoleV1::User,
        content: "How many sessions?".into(),
    }];
    let router = build_chat_router_request_v2(&ChatRouterPromptInputV2 {
        current_time_local: "2026-11-09T12:00:00+01:00".into(),
        turns: turns.clone(),
        tool_results: vec![],
    })
    .unwrap();
    let planner = build_chat_query_planner_request_v2(
        &ChatQueryPlannerPromptInputV2 {
            current_time_local: "2026-11-09T12:00:00+01:00".into(),
            dataset: ChatDatasetV2::Sessions,
            intent: ChatQueryIntentV2::Aggregate,
            comparison_ids: vec![],
            turns,
            tool_results: vec![],
        },
        &["session_id"],
        &[],
        &[],
    )
    .unwrap();

    assert!(uses_greedy_structured_sampling(&router));
    assert!(uses_greedy_structured_sampling(&planner));
    assert!(!uses_greedy_structured_sampling(
        &build_analysis_request_v1(&analysis_prompt_input()).unwrap()
    ));
    assert!(!uses_greedy_structured_sampling(&request("plain text")));
}

#[test]
fn v2_router_and_dataset_planner_are_closed_and_separate() {
    let router = build_chat_router_request_v2(&ChatRouterPromptInputV2 {
        current_time_local: "2026-11-09T12:00:00+01:00".into(),
        turns: vec![ChatTurnV1 {
            role: ChatTurnRoleV1::User,
            content: "Show my laps".into(),
        }],
        tool_results: vec![],
    })
    .unwrap();
    assert_eq!(router.contract.version, "chat_tool_router.v2");
    assert!(router.messages[1].content.contains("+01:00"));
    assert!(router.messages[0]
        .content
        .contains("Route only the latest user request"));
    assert!(router.messages[0]
        .content
        .contains("'hi' and 'how can you help me?' use respond"));
    assert!(router.messages[0]
        .content
        .contains("'how many sessions did I have this month?' uses sessions with aggregate"));
    assert!(router.messages[0]
        .content
        .contains("'what is my fastest lap at a track?' uses laps with rows"));
    assert!(router.messages[0]
        .content
        .contains("'compare my last two sessions' uses sessions with compare"));
    assert_eq!(
        parse_chat_router_output_v2(
            r#"{"action":"query_user_data","dataset":"laps","intent":"rows"}"#
        )
        .unwrap(),
        ChatRouterSelectionV2::QueryUserData {
            dataset: ChatDatasetV2::Laps,
            intent: ChatQueryIntentV2::Rows,
        }
    );
    assert!(parse_chat_router_output_v2(r#"{"action":"list_sessions","limit":20}"#).is_err());

    let planner = build_chat_query_planner_request_v2(
        &ChatQueryPlannerPromptInputV2 {
            current_time_local: "2026-11-09T12:00:00+01:00".into(),
            dataset: ChatDatasetV2::Laps,
            intent: ChatQueryIntentV2::Rows,
            comparison_ids: vec![],
            turns: vec![ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "Show my laps".into(),
            }],
            tool_results: vec![],
        },
        &["lap_id", "lap_time_ms"],
        &["lap_time_ms"],
        &[],
    )
    .unwrap();
    assert_eq!(planner.contract.version, "chat_query_planner.v2");
    assert!(planner.messages[0]
        .content
        .contains("For a record count, use operation count with field '*'"));
    assert!(planner.messages[0]
        .content
        .contains("Never use compare for a greeting, a count, a single-record lookup, or a fastest/best question"));
    assert!(planner.messages[0]
        .content
        .contains("both real record IDs already appear"));
    assert!(planner.messages[0]
        .content
        .contains("record_not_found, invalid_field, or invalid_filter"));
    assert!(planner.messages[0]
        .content
        .contains("The schema exposes exactly one permitted mode"));
    assert!(planner.messages[0]
        .content
        .contains("the backend forces the identity field, offset 0, and limit 2"));
    assert!(planner.messages[0]
        .content
        .contains("For natural-language names such as track, car, game, or setup names, normally use contains"));
    let schema = request_schema(&planner);
    assert!(schema.contains("lap_time_ms"));
    assert!(!schema.contains("source_path"));
    assert!(json_schema_to_grammar(schema).is_ok());

    let schema: Value = serde_json::from_str(schema).unwrap();
    assert_eq!(schema["oneOf"].as_array().unwrap().len(), 1);
    assert_eq!(
        schema.pointer("/oneOf/0/properties/mode/const"),
        Some(&json!("rows"))
    );
    assert_eq!(
        schema.pointer("/oneOf/0/required").unwrap(),
        &json!(["mode", "fields"])
    );
    let filter_variants = schema
        .pointer("/oneOf/0/properties/filters/items/oneOf")
        .and_then(Value::as_array)
        .unwrap();
    assert_eq!(filter_variants.len(), 5);
    for variant in &filter_variants[..4] {
        assert!(variant["required"]
            .as_array()
            .unwrap()
            .contains(&json!("value")));
    }
    assert!(!filter_variants[4]["properties"]
        .as_object()
        .unwrap()
        .contains_key("value"));
    let row_sort_fields = schema
        .pointer("/oneOf/0/properties/sort/items/properties/field/enum")
        .and_then(Value::as_array)
        .unwrap();
    assert_eq!(
        row_sort_fields,
        &vec![json!("lap_id"), json!("lap_time_ms")]
    );
    let aggregate_planner = build_chat_query_planner_request_v2(
        &ChatQueryPlannerPromptInputV2 {
            current_time_local: "2026-11-09T12:00:00+01:00".into(),
            dataset: ChatDatasetV2::Laps,
            intent: ChatQueryIntentV2::Aggregate,
            comparison_ids: vec![],
            turns: vec![ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "How consistent are my laps?".into(),
            }],
            tool_results: vec![],
        },
        &["lap_id", "lap_time_ms"],
        &["lap_time_ms"],
        &[],
    )
    .unwrap();
    let aggregate_schema: Value = serde_json::from_str(request_schema(&aggregate_planner)).unwrap();
    assert_eq!(aggregate_schema["oneOf"].as_array().unwrap().len(), 1);
    assert_eq!(
        aggregate_schema.pointer("/oneOf/0/properties/mode/const"),
        Some(&json!("aggregate"))
    );
    assert_eq!(
        aggregate_schema.pointer("/oneOf/0/required").unwrap(),
        &json!(["mode", "metrics"])
    );
    let aggregate_sort_fields = aggregate_schema
        .pointer("/oneOf/0/properties/sort/items/properties/field/enum")
        .and_then(Value::as_array)
        .unwrap();
    assert!(aggregate_sort_fields.contains(&json!("median_lap_time_ms")));
    assert!(aggregate_sort_fields.contains(&json!("consistency_lap_time_ms_score")));
    assert!(!aggregate_sort_fields.contains(&json!("source_path")));

    assert_eq!(
        parse_chat_query_output_v2(r#"{"mode":"rows","fields":["lap_id"]}"#).unwrap(),
        ChatStructuredQueryV2::Rows {
            fields: vec!["lap_id".into()],
            filters: vec![],
            date_range: None,
            sort: vec![],
            limit: 20,
            offset: 0,
        }
    );
    assert_eq!(
        parse_chat_query_output_v2(
            r#"{"mode":"aggregate","metrics":[{"operation":"count","field":"*"}]}"#
        )
        .unwrap(),
        ChatStructuredQueryV2::Aggregate {
            metrics: vec![ChatMetricV2 {
                operation: ChatMetricOperationV2::Count,
                field: "*".into(),
            }],
            filters: vec![],
            date_range: None,
            group_by: vec![],
            time_field: None,
            time_bucket: None,
            sort: vec![],
            limit: 20,
        }
    );
}

#[test]
fn v2_router_schema_and_parser_cover_only_the_current_actions_and_datasets() {
    let schema: Value = serde_json::from_str(CHAT_TOOL_ROUTER_OUTPUT_SCHEMA_V2).unwrap();
    let variants = schema["oneOf"].as_array().unwrap();
    let actions = variants
        .iter()
        .map(|variant| variant["properties"]["action"]["const"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        actions,
        vec![
            "respond",
            "query_user_data",
            "summarize_lap_telemetry",
            "summarize_session_telemetry",
            "compare_lap_telemetry",
        ]
    );
    assert_eq!(
        variants[1]["properties"]["dataset"]["enum"]
            .as_array()
            .unwrap()
            .len(),
        14
    );
    assert_eq!(
        variants[1]["properties"]["intent"]["enum"],
        json!(["rows", "aggregate", "compare"])
    );
    assert_eq!(variants[4]["properties"]["lap_ids"]["minItems"], json!(2));
    assert_eq!(variants[4]["properties"]["lap_ids"]["maxItems"], json!(2));
    assert!(json_schema_to_grammar(CHAT_TOOL_ROUTER_OUTPUT_SCHEMA_V2).is_ok());

    assert_eq!(
        parse_chat_router_output_v2(r#"{"action":"respond"}"#).unwrap(),
        ChatRouterSelectionV2::Respond {}
    );
    assert_eq!(
        parse_chat_router_output_v2(r#"{"action":"summarize_lap_telemetry","lap_id":"lap-1"}"#)
            .unwrap(),
        ChatRouterSelectionV2::SummarizeLapTelemetry {
            lap_id: "lap-1".into()
        }
    );
    assert_eq!(
        parse_chat_router_output_v2(
            r#"{"action":"summarize_session_telemetry","session_id":"session-1"}"#
        )
        .unwrap(),
        ChatRouterSelectionV2::SummarizeSessionTelemetry {
            session_id: "session-1".into()
        }
    );
    assert_eq!(
        parse_chat_router_output_v2(
            r#"{"action":"compare_lap_telemetry","lap_ids":["lap-1","lap-2"]}"#
        )
        .unwrap(),
        ChatRouterSelectionV2::CompareLapTelemetry {
            lap_ids: vec!["lap-1".into(), "lap-2".into()]
        }
    );
    assert!(parse_chat_router_output_v2(
        r#"{"action":"compare_laps","lap_ids":["lap-1","lap-2"]}"#
    )
    .is_err());
    assert!(parse_chat_router_output_v2(r#"{"action":"respond","sql":"SELECT 1"}"#).is_err());
}

#[test]
fn v2_planner_schema_disables_unavailable_capabilities_and_keeps_all_bounds() {
    let rows_planner = build_chat_query_planner_request_v2(
        &ChatQueryPlannerPromptInputV2 {
            current_time_local: "2026-11-09T12:00:00+01:00".into(),
            dataset: ChatDatasetV2::Cars,
            intent: ChatQueryIntentV2::Rows,
            comparison_ids: vec![],
            turns: vec![ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "List cars".into(),
            }],
            tool_results: vec![],
        },
        &["car_id", "name", "car_class"],
        &[],
        &[],
    )
    .unwrap();
    let rows_schema_text = request_schema(&rows_planner);
    assert!(json_schema_to_grammar(rows_schema_text).is_ok());
    let rows_schema: Value = serde_json::from_str(rows_schema_text).unwrap();

    assert_eq!(
        rows_schema.pointer("/oneOf/0/properties/date_range/type"),
        Some(&json!("null"))
    );
    assert_eq!(rows_schema["oneOf"].as_array().unwrap().len(), 1);
    assert_eq!(
        rows_schema.pointer("/oneOf/0/properties/mode/const"),
        Some(&json!("rows"))
    );
    for (pointer, expected) in [
        ("/oneOf/0/properties/fields/maxItems", 12),
        ("/oneOf/0/properties/filters/maxItems", 8),
        ("/oneOf/0/properties/sort/maxItems", 2),
        ("/oneOf/0/properties/limit/maximum", 50),
        ("/oneOf/0/properties/offset/maximum", 1000),
    ] {
        assert_eq!(
            rows_schema.pointer(pointer),
            Some(&json!(expected)),
            "{pointer}"
        );
    }

    let aggregate_planner = build_chat_query_planner_request_v2(
        &ChatQueryPlannerPromptInputV2 {
            current_time_local: "2026-11-09T12:00:00+01:00".into(),
            dataset: ChatDatasetV2::Cars,
            intent: ChatQueryIntentV2::Aggregate,
            comparison_ids: vec![],
            turns: vec![ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "Count cars by class".into(),
            }],
            tool_results: vec![],
        },
        &["car_id", "name", "car_class"],
        &[],
        &[],
    )
    .unwrap();
    let aggregate_schema_text = request_schema(&aggregate_planner);
    assert!(json_schema_to_grammar(aggregate_schema_text).is_ok());
    let aggregate_schema: Value = serde_json::from_str(aggregate_schema_text).unwrap();
    assert_eq!(
        aggregate_schema.pointer("/oneOf/0/properties/date_range/type"),
        Some(&json!("null"))
    );
    assert_eq!(
        aggregate_schema.pointer("/oneOf/0/properties/time_field/type"),
        Some(&json!("null"))
    );
    assert_eq!(
        aggregate_schema
            .pointer("/oneOf/0/properties/metrics/items/oneOf")
            .and_then(Value::as_array)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(aggregate_schema["oneOf"].as_array().unwrap().len(), 1);
    assert_eq!(
        aggregate_schema.pointer("/oneOf/0/properties/mode/const"),
        Some(&json!("aggregate"))
    );
    for (pointer, expected) in [
        ("/oneOf/0/properties/metrics/maxItems", 6),
        ("/oneOf/0/properties/group_by/maxItems", 2),
    ] {
        assert_eq!(
            aggregate_schema.pointer(pointer),
            Some(&json!(expected)),
            "{pointer}"
        );
    }

    let compare_planner = build_chat_query_planner_request_v2(
        &ChatQueryPlannerPromptInputV2 {
            current_time_local: "2026-11-09T12:00:00+01:00".into(),
            dataset: ChatDatasetV2::Cars,
            intent: ChatQueryIntentV2::Compare,
            comparison_ids: vec!["car-1".into(), "car-2".into()],
            turns: vec![ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "Compare these cars".into(),
            }],
            tool_results: vec![],
        },
        &["car_id", "name", "car_class"],
        &[],
        &[],
    )
    .unwrap();
    let compare_schema_text = request_schema(&compare_planner);
    assert!(json_schema_to_grammar(compare_schema_text).is_ok());
    let compare_schema: Value = serde_json::from_str(compare_schema_text).unwrap();
    assert_eq!(compare_schema["oneOf"].as_array().unwrap().len(), 1);
    assert_eq!(
        compare_schema.pointer("/oneOf/0/properties/mode/const"),
        Some(&json!("compare"))
    );
    assert_eq!(
        compare_schema.pointer("/oneOf/0/properties/ids/minItems"),
        Some(&json!(2))
    );
    assert_eq!(
        compare_schema.pointer("/oneOf/0/properties/ids/maxItems"),
        Some(&json!(2))
    );
}

#[test]
fn v2_grounded_prompt_uses_v2_result_names_and_sort_semantics() {
    let request = build_chat_grounded_request_v2(
        &ChatGroundedPromptInputV2 {
            current_time_local: "2026-11-09T12:00:00+01:00".into(),
            turns: vec![ChatTurnV1 {
                role: ChatTurnRoleV1::User,
                content: "How many sessions did I have?".into(),
            }],
            tool_results: vec![ChatToolResult {
                tool_name: "query_user_data".into(),
                arguments: json!({}),
                result: json!({"ok":true,"data":{"meta":{"total_matches":12,"truncated":true}}}),
            }],
        },
        false,
    )
    .unwrap();

    assert_eq!(request.contract.version, "chat_grounded.v2");
    assert!(request.messages[0].content.contains("total_matches"));
    assert!(request.messages[0]
        .content
        .contains("do not assume records are newest-first"));
    assert!(request.messages[0]
        .content
        .contains("Answer only the latest user request"));
    assert!(request.messages[0]
        .content
        .contains("do not append facts from earlier turns"));
    assert!(request.messages[0]
        .content
        .contains("racing durations such as 1:51.812 instead of 111812 as raw milliseconds"));
    assert!(!request.messages[0]
        .content
        .contains("total_matching_sessions"));
}

#[test]
fn analysis_builder_uses_the_v1_settings_and_delimited_stable_input() {
    let request = build_analysis_request_v1(&analysis_prompt_input()).unwrap();

    assert_eq!(request.contract.purpose, AiPurpose::Analysis);
    assert_eq!(request.contract.version, ANALYSIS_PROMPT_VERSION);
    assert_eq!(request.reasoning_mode, AiReasoningMode::NonThinking);
    assert_eq!(request_schema(&request), ANALYSIS_OUTPUT_SCHEMA_V1);
    assert_eq!(request.maximum_output_tokens, 1_024);
    assert_eq!(request.messages[0].role, AiRole::System);
    assert!(!request.messages[0].content.contains("session-123"));

    let data = delimited_request_json(
        &request,
        "BEGIN_ANALYSIS_DATA_JSON",
        "END_ANALYSIS_DATA_JSON",
    );
    assert_eq!(
        data,
        serde_json::json!({
            "session": {
                "session_id": "session-123",
                "game_id": "acc",
                "layout_id": "spa",
                "car_id": "car-42",
                "session_type": "practice",
                "conditions": "dry",
                "lap_count": 12,
                "valid_lap_count": 10,
                "best_lap_time_ms": 142500,
                "average_lap_time_ms": 144250.5,
                "reference_lap_id": "lap-7"
            },
            "metrics": [{
                "metrics_type": "braking_consistency",
                "value": 82,
                "raw_value": 0.82,
                "unit": "score",
                "confidence": 0.95,
                "sample_count": 10
            }],
            "feedback": [{
                "feedback_type": "late_braking",
                "message": "Brake earlier for the final chicane.",
                "corner": 18,
                "severity": "medium",
                "confidence": 0.9,
                "estimated_time_loss": 140,
                "evidence": "Eight valid laps show the same braking pattern.",
                "supporting_lap_ids": ["lap-3", "lap-7"],
                "track_position_start": 0.94,
                "track_position_end": 0.97
            }]
        })
    );
}

#[test]
fn training_builder_uses_the_v1_settings_and_delimited_stable_input() {
    let request = build_training_plan_request_v1(&training_plan_prompt_input()).unwrap();

    assert_eq!(request.contract.purpose, AiPurpose::TrainingPlan);
    assert_eq!(request.contract.version, TRAINING_PLAN_PROMPT_VERSION);
    assert_eq!(request.reasoning_mode, AiReasoningMode::NonThinking);
    assert_eq!(request_schema(&request), TRAINING_PLAN_OUTPUT_SCHEMA_V1);
    assert_eq!(request.maximum_output_tokens, 2_048);
    assert_eq!(request.messages[0].role, AiRole::System);
    assert!(!request.messages[0].content.contains("plan-1"));

    let data = delimited_request_json(
        &request,
        "BEGIN_TRAINING_PLAN_DATA_JSON",
        "END_TRAINING_PLAN_DATA_JSON",
    );
    assert_eq!(
        data,
        serde_json::json!({
            "focus_metric": {
                "metric_id": "braking_consistency",
                "score": 68,
                "confidence": 0.88,
                "trend": "improving"
            },
            "recent_strengths": ["Stable corner exits"],
            "recent_weaknesses": ["Inconsistent brake release"],
            "game_id": "acc",
            "track_name": "Spa-Francorchamps",
            "car_class": "GT3",
            "coaching_style": "concise",
            "intensity": "moderate",
            "deterministic_draft": {
                "plan_id": "plan-1",
                "current_name": "Braking block",
                "current_description": "Two-week consistency block",
                "weeks": [{
                    "week_id": "week-1",
                    "week_number": 1,
                    "current_name": "Release control",
                    "current_description": "Build repeatability",
                    "scheduled_start_date": "2026-11-02",
                    "scheduled_end_date": "2026-11-08",
                    "workouts": [{
                        "workout_id": "workout-1",
                        "order_number": 1,
                        "current_name": "Threshold drill",
                        "current_description": "Repeat the braking zone",
                        "duration_minutes": 30,
                        "layout_id": "spa"
                    }]
                }]
            }
        })
    );
}

#[test]
fn v1_structured_output_schemas_convert_to_llama_grammars() {
    for schema in [
        ANALYSIS_OUTPUT_SCHEMA_V1,
        TRAINING_PLAN_OUTPUT_SCHEMA_V1,
        CHAT_TOOL_SELECTION_OUTPUT_SCHEMA_V1,
    ] {
        let grammar = json_schema_to_grammar(schema).unwrap();
        assert!(grammar.contains("root"));
    }
}

#[test]
fn analysis_output_parser_accepts_valid_v1_output() {
    let output = parse_analysis_output_v1(
        r#"{
            "session_summary": "A consistent dry practice session.",
            "main_strengths": ["Stable exits"],
            "main_weaknesses": ["Late brake release"],
            "prioritized_actions": [{
                "priority": 1,
                "action": "Release the brake progressively.",
                "explanation": "It improves balance at turn-in."
            }]
        }"#,
    )
    .unwrap();

    assert_eq!(output.session_summary, "A consistent dry practice session.");
    assert_eq!(output.main_strengths, ["Stable exits"]);
    assert_eq!(output.main_weaknesses, ["Late brake release"]);
    assert_eq!(output.prioritized_actions.len(), 1);
    assert_eq!(output.prioritized_actions[0].priority, 1);
}

#[test]
fn analysis_output_parser_rejects_invalid_v1_structures() {
    let invalid_outputs = [
        r#"{"session_summary":"Summary","main_strengths":[],"main_weaknesses":[]}"#,
        r#"{"session_summary":"Summary","main_strengths":"none","main_weaknesses":[],"prioritized_actions":[]}"#,
        r#"{"session_summary":"Summary","main_strengths":[],"main_weaknesses":[],"prioritized_actions":[],"unexpected":true}"#,
    ];

    for output in invalid_outputs {
        assert_contract_parse_error(parse_analysis_output_v1(output).unwrap_err());
    }
}

#[test]
fn training_output_parser_accepts_valid_v1_output() {
    let output = parse_training_plan_output_v1(
        r#"{
            "plan_name": "Controlled Braking",
            "plan_description": "Improve repeatability over two weeks.",
            "weeks": [{
                "week_id": "week-1",
                "description": "Build a stable baseline.",
                "objective": "Repeat the target braking point.",
                "workouts": [{
                    "workout_id": "workout-1",
                    "instructions": "Run five consistent laps.",
                    "success_criteria": "Four laps within two tenths."
                }]
            }]
        }"#,
    )
    .unwrap();

    assert_eq!(output.plan_name, "Controlled Braking");
    assert_eq!(output.weeks.len(), 1);
    assert_eq!(output.weeks[0].week_id, "week-1");
    assert_eq!(output.weeks[0].workouts[0].workout_id, "workout-1");
}

#[test]
fn training_output_parser_rejects_invalid_v1_structures() {
    let invalid_outputs = [
        r#"{"plan_name":"Plan","plan_description":"Description"}"#,
        r#"{"plan_name":"Plan","plan_description":"Description","weeks":{}}"#,
        r#"{"plan_name":"Plan","plan_description":"Description","weeks":[],"unexpected":true}"#,
    ];

    for output in invalid_outputs {
        assert_contract_parse_error(parse_training_plan_output_v1(output).unwrap_err());
    }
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
    assert_eq!(
        accumulator.push(" continued"),
        Some(" continued".to_string())
    );
}

#[test]
fn thinking_generation_requires_a_closing_marker_and_final_answer() {
    let mut incomplete = AnswerAccumulator::new(AiReasoningMode::Thinking);
    assert_eq!(incomplete.push("private reasoning only"), None);

    let error = validate_final_answer(AiReasoningMode::Thinking, &incomplete).unwrap_err();
    assert_eq!(error.code, "generation_failed");

    let mut complete = AnswerAccumulator::new(AiReasoningMode::Thinking);
    assert_eq!(
        complete.push("reasoning</think>answer"),
        Some("answer".into())
    );
    assert!(validate_final_answer(AiReasoningMode::Thinking, &complete).is_ok());
    assert!(validate_final_answer(
        AiReasoningMode::NonThinking,
        &AnswerAccumulator::new(AiReasoningMode::NonThinking),
    )
    .is_ok());
}

#[test]
fn request_queue_is_fifo_and_holds_eight_waiting_requests() {
    let (sender, receiver) = bounded_request_queue(REQUEST_QUEUE_CAPACITY);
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
fn token_throughput_is_finite_and_uses_generation_time() {
    assert_eq!(
        calculate_tokens_per_second(10, Duration::from_millis(500)),
        20.0
    );
    assert_eq!(calculate_tokens_per_second(0, Duration::ZERO), 0.0);
    assert_eq!(calculate_tokens_per_second(10, Duration::ZERO), 0.0);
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
fn unavailable_model_rejects_requests_without_using_the_backend() {
    let control = MockBackendControl::scripted([], []);
    let test = test_runtime(
        Arc::clone(&control),
        false,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let error = submit_error(&test.runtime, "unavailable");
    assert_eq!(error.code, "model_not_installed");

    let snapshot = control.snapshot();
    assert_eq!(snapshot.load_calls, 0);
    assert!(snapshot.generation_order.is_empty());
}

// two threads are needed for concurrent database checks
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn training_personalization_completes_without_holding_the_database_mutex() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [MockAction::Block(vec![valid_training_plan_ai_output()])],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let (db_connection, job) = training_plan_ai_job();
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let emitted_statuses = Arc::clone(&statuses);
    let notify = move |_: &str, status: TrainingPlanAiStatus| {
        lock_unpoisoned(&emitted_statuses).push(status);
    };

    let runner = run_training_plan_ai_enhancement_with_dependencies(
        &db_connection,
        &test.runtime,
        job,
        &notify,
    );
    let observer = async {
        control.wait_for_generation_count(1);
        let guard = db_connection
            .try_lock()
            .expect("database mutex should be available during inference");
        drop(guard);
        control.release_one();
    };
    let (result, ()) = tokio::join!(runner, observer);
    result.unwrap();

    let conn = lock_unpoisoned(&db_connection);
    let enhancement = get_training_plan_ai_enhancement_by_id(&conn, "plan-1")
        .unwrap()
        .unwrap();
    assert_eq!(enhancement.status, TrainingPlanAiStatus::Completed);
    assert_eq!(enhancement.provenance.model_id, TEST_MODEL_ID);
    assert_eq!(enhancement.provenance.model_revision, TEST_MODEL_REVISION);
    assert_eq!(
        enhancement.provenance.model_sha256.as_deref(),
        Some(TEST_MODEL_SHA256)
    );
    assert_eq!(
        enhancement.provenance.quantization.as_deref(),
        Some(TEST_MODEL_QUANTIZATION)
    );
    assert_eq!(
        enhancement.provenance.reasoning_mode.as_deref(),
        Some("non_thinking")
    );
    assert_eq!(enhancement.provenance.sampling_seed, None);
    assert_eq!(
        enhancement.output.unwrap().plan_name,
        "Personalized braking plan"
    );

    let deterministic_name: String = conn
        .query_row(
            "SELECT name FROM training_plans WHERE id = 'plan-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(deterministic_name, "Practice pace");
    assert_eq!(
        lock_unpoisoned(&statuses).as_slice(),
        &[TrainingPlanAiStatus::Completed]
    );
}

// two threads are needed for concurrent database checks
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn training_personalization_preserves_fallback_for_failure_unavailable_and_cancellation() {
    let failure_control = MockBackendControl::scripted(
        [Ok(())],
        [MockAction::Fail(AiEngineError::generation_failed(
            "mock failure",
        ))],
    );
    let failure_runtime = test_runtime(
        failure_control,
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (failure_db, failure_job) = training_plan_ai_job();
    run_training_plan_ai_enhancement_with_dependencies(
        &failure_db,
        &failure_runtime.runtime,
        failure_job,
        &|_, _| {},
    )
    .await
    .unwrap();

    assert_eq!(
        get_training_plan_ai_enhancement_by_id(&lock_unpoisoned(&failure_db), "plan-1")
            .unwrap()
            .unwrap()
            .status,
        TrainingPlanAiStatus::Failed
    );

    let unavailable_runtime = test_runtime(
        MockBackendControl::scripted([], []),
        false,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (unavailable_db, unavailable_job) = training_plan_ai_job();
    run_training_plan_ai_enhancement_with_dependencies(
        &unavailable_db,
        &unavailable_runtime.runtime,
        unavailable_job,
        &|_, _| {},
    )
    .await
    .unwrap();

    assert_eq!(
        get_training_plan_ai_enhancement_by_id(&lock_unpoisoned(&unavailable_db), "plan-1",)
            .unwrap()
            .unwrap()
            .status,
        TrainingPlanAiStatus::NotAvailable
    );

    let cancellation_control =
        MockBackendControl::scripted([Ok(())], [MockAction::WaitForCancellation]);
    let cancellation_runtime = test_runtime(
        Arc::clone(&cancellation_control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (cancellation_db, cancellation_job) = training_plan_ai_job();
    let cancellation_state = AppState {
        db_connection: Arc::clone(&cancellation_db),
        telemetry: Default::default(),
    };
    let runner = run_training_plan_ai_enhancement_with_dependencies(
        &cancellation_db,
        &cancellation_runtime.runtime,
        cancellation_job,
        &|_, _| {},
    );
    let cancel = async {
        cancellation_control.wait_for_generation_count(1);
        assert!(cancel_training_plan_with_ai(
            &cancellation_state,
            &cancellation_runtime.runtime,
            "plan-1".to_string(),
        )
        .unwrap());
        cancellation_control.wake();
    };
    let (result, ()) = tokio::join!(runner, cancel);
    result.unwrap();

    let conn = lock_unpoisoned(&cancellation_db);
    let cancelled = get_training_plan_ai_enhancement_by_id(&conn, "plan-1")
        .unwrap()
        .unwrap();
    assert_eq!(cancelled.status, TrainingPlanAiStatus::Cancelled);
    assert!(cancelled.output.is_none());
    let plan_status: String = conn
        .query_row(
            "SELECT status FROM training_plans WHERE id = 'plan-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(plan_status, "cancelled");
}

// two threads are needed for concurrent database checks
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_interpretation_completes_without_holding_the_database_mutex() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [MockAction::Block(vec![valid_session_ai_output()])],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let (db_connection, job) = session_ai_job();
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let emitted_statuses = Arc::clone(&statuses);
    let notify = move |_: &str, status: SessionAiAnalysisStatus| {
        lock_unpoisoned(&emitted_statuses).push(status);
    };

    let runner =
        run_session_ai_analysis_with_dependencies(&db_connection, &test.runtime, job, &notify);
    let observer = async {
        control.wait_for_generation_count(1);
        let guard = db_connection
            .try_lock()
            .expect("database mutex should be available during inference");
        drop(guard);
        control.release_one();
    };
    let (result, ()) = tokio::join!(runner, observer);
    result.unwrap();

    let conn = lock_unpoisoned(&db_connection);
    let analysis = get_session_ai_analysis_by_id(&conn, "session-1")
        .unwrap()
        .unwrap();
    assert_eq!(analysis.status, SessionAiAnalysisStatus::Completed);
    assert_eq!(analysis.provenance.model_id, TEST_MODEL_ID);
    assert_eq!(analysis.provenance.model_revision, TEST_MODEL_REVISION);
    assert_eq!(
        analysis.provenance.model_sha256.as_deref(),
        Some(TEST_MODEL_SHA256)
    );
    assert_eq!(
        analysis.provenance.quantization.as_deref(),
        Some(TEST_MODEL_QUANTIZATION)
    );
    assert_eq!(
        analysis.provenance.reasoning_mode.as_deref(),
        Some("non_thinking")
    );
    assert_eq!(analysis.provenance.sampling_seed, None);

    let output = analysis.output.unwrap();
    assert_eq!(output.main_strengths, ["Stable exits"]);
    assert_eq!(output.prioritized_actions[0].priority, 1);
    assert_eq!(
        lock_unpoisoned(&statuses).as_slice(),
        &[SessionAiAnalysisStatus::Completed]
    );
    assert_eq!(
        get_session_by_id(&conn, "session-1")
            .unwrap()
            .analysis_status,
        "completed"
    );
}

// two threads are needed for concurrent database checks
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_interpretation_failure_unavailable_and_stale_results_preserve_baseline() {
    let failure_runtime = test_runtime(
        MockBackendControl::scripted(
            [Ok(())],
            [MockAction::Fail(AiEngineError::generation_failed(
                "mock failure",
            ))],
        ),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (failure_db, failure_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &failure_db,
        &failure_runtime.runtime,
        failure_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    let failure_conn = lock_unpoisoned(&failure_db);
    assert_eq!(
        get_session_ai_analysis_by_id(&failure_conn, "session-1")
            .unwrap()
            .unwrap()
            .status,
        SessionAiAnalysisStatus::Failed
    );
    assert_eq!(
        get_session_by_id(&failure_conn, "session-1")
            .unwrap()
            .analysis_status,
        "completed"
    );
    drop(failure_conn);

    let late_unavailable_runtime = test_runtime(
        MockBackendControl::scripted(
            [Ok(())],
            [MockAction::Fail(AiEngineError::model_not_installed())],
        ),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (late_unavailable_db, late_unavailable_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &late_unavailable_db,
        &late_unavailable_runtime.runtime,
        late_unavailable_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    assert_eq!(
        get_session_ai_analysis_by_id(&lock_unpoisoned(&late_unavailable_db), "session-1",)
            .unwrap()
            .unwrap()
            .status,
        SessionAiAnalysisStatus::NotAvailable
    );

    let unavailable_runtime = test_runtime(
        MockBackendControl::scripted([], []),
        false,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (unavailable_db, unavailable_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &unavailable_db,
        &unavailable_runtime.runtime,
        unavailable_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    assert_eq!(
        get_session_ai_analysis_by_id(&lock_unpoisoned(&unavailable_db), "session-1")
            .unwrap()
            .unwrap()
            .status,
        SessionAiAnalysisStatus::NotAvailable
    );

    let stale_control = MockBackendControl::scripted(
        [Ok(())],
        [MockAction::Block(vec![valid_session_ai_output()])],
    );
    let stale_runtime = test_runtime(
        Arc::clone(&stale_control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (stale_db, stale_job) = session_ai_job();
    let emitted = Arc::new(Mutex::new(Vec::new()));
    let emitted_clone = Arc::clone(&emitted);
    let notify = move |_: &str, status: SessionAiAnalysisStatus| {
        lock_unpoisoned(&emitted_clone).push(status)
    };

    let runner = run_session_ai_analysis_with_dependencies(
        &stale_db,
        &stale_runtime.runtime,
        stale_job,
        &notify,
    );
    let replace = async {
        stale_control.wait_for_generation_count(1);
        save_pending_session_ai_analysis(
            &lock_unpoisoned(&stale_db),
            "session-1",
            "generation-2",
            &test_model_provenance(),
            ANALYSIS_PROMPT_VERSION,
            AiReasoningMode::NonThinking.as_str(),
            None,
            "2026-10-31T12:00:00Z",
        )
        .unwrap();
        stale_control.release_one();
    };
    let (result, ()) = tokio::join!(runner, replace);
    result.unwrap();

    let current = get_session_ai_analysis_by_id(&lock_unpoisoned(&stale_db), "session-1")
        .unwrap()
        .unwrap();
    assert_eq!(current.generation_id, "generation-2");
    assert_eq!(current.status, SessionAiAnalysisStatus::Pending);
    assert!(lock_unpoisoned(&emitted).is_empty());
}

// two threads are needed for concurrent database checks
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_interpretation_maps_runtime_and_output_errors_to_failed() {
    let load_failure_runtime = test_runtime(
        MockBackendControl::scripted([Err(AiEngineError::model_load_failed())], []),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (load_failure_db, load_failure_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &load_failure_db,
        &load_failure_runtime.runtime,
        load_failure_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    assert_session_ai_failure(&load_failure_db, "model_load_failed");

    let parse_failure_runtime = test_runtime(
        MockBackendControl::scripted([Ok(())], [MockAction::Succeed(vec!["not-json".into()])]),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (parse_failure_db, parse_failure_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &parse_failure_db,
        &parse_failure_runtime.runtime,
        parse_failure_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    assert_session_ai_failure(&parse_failure_db, "generation_failed");

    let validation_failure_runtime = test_runtime(
        MockBackendControl::scripted(
            [Ok(())],
            [MockAction::Succeed(vec![r#"{
                    "session_summary":" ",
                    "main_strengths":[],
                    "main_weaknesses":[],
                    "prioritized_actions":[{
                        "priority":1,
                        "action":"Action",
                        "explanation":"Explanation"
                    }]
                }"#
            .into()])],
        ),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (validation_failure_db, validation_failure_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &validation_failure_db,
        &validation_failure_runtime.runtime,
        validation_failure_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    assert_session_ai_failure(&validation_failure_db, "validation_failed");

    let cancellation_control =
        MockBackendControl::scripted([Ok(())], [MockAction::WaitForCancellation]);
    let cancellation_runtime = test_runtime(
        Arc::clone(&cancellation_control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let (cancellation_db, cancellation_job) = session_ai_job();
    let cancellation_runner = run_session_ai_analysis_with_dependencies(
        &cancellation_db,
        &cancellation_runtime.runtime,
        cancellation_job,
        &|_, _| {},
    );
    let cancel_current_request = async {
        cancellation_control.wait_for_generation_count(1);
        let request_id = {
            let conn = lock_unpoisoned(&cancellation_db);
            get_session_ai_analysis_by_id(&conn, "session-1")
                .unwrap()
                .unwrap()
                .runtime_request_id
                .unwrap()
        };
        cancellation_runtime
            .runtime
            .cancel_request(&request_id)
            .unwrap();
    };
    let (cancellation_result, ()) = tokio::join!(cancellation_runner, cancel_current_request);
    cancellation_result.unwrap();
    assert_session_ai_failure(&cancellation_db, "cancelled");

    let queue_control = MockBackendControl::scripted(
        [Ok(())],
        [
            MockAction::WaitForCancellation,
            MockAction::Succeed(vec!["queued".into()]),
        ],
    );
    let queue_runtime = test_runtime(
        Arc::clone(&queue_control),
        true,
        test_config(1, IDLE_UNLOAD_TIMEOUT),
    );
    let active = queue_runtime.runtime.submit(request("active")).unwrap();
    queue_control.wait_for_generation_count(1);
    let queued = queue_runtime.runtime.submit(request("queued")).unwrap();
    let (queue_failure_db, queue_failure_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &queue_failure_db,
        &queue_runtime.runtime,
        queue_failure_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    assert_session_ai_failure(&queue_failure_db, "queue_full");
    queue_runtime
        .runtime
        .cancel_request(&active.request_id)
        .unwrap();
    queue_runtime
        .runtime
        .cancel_request(&queued.request_id)
        .unwrap();
    assert_eq!(result(active).await.unwrap_err().code, "cancelled");
    assert_eq!(result(queued).await.unwrap_err().code, "cancelled");

    let shutdown_runtime = test_runtime(
        MockBackendControl::scripted([], []),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    shutdown_runtime.runtime.shutdown();
    let (shutdown_db, shutdown_job) = session_ai_job();
    run_session_ai_analysis_with_dependencies(
        &shutdown_db,
        &shutdown_runtime.runtime,
        shutdown_job,
        &|_, _| {},
    )
    .await
    .unwrap();
    assert_session_ai_failure(&shutdown_db, "runtime_busy");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lazy_loading_reuses_one_model_and_processes_requests_fifo() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [
            MockAction::Block(vec!["first-result".to_string()]),
            MockAction::Succeed(vec!["second-result".to_string()]),
            MockAction::Succeed(vec!["third-result".to_string()]),
        ],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let first = test.runtime.submit(request("first")).unwrap();
    control.wait_for_generation_count(1);
    let second = test.runtime.submit(request("second")).unwrap();
    let third = test.runtime.submit(request("third")).unwrap();
    control.release_one();

    let first = result(first).await.unwrap();
    let second = result(second).await.unwrap();
    let third = result(third).await.unwrap();
    assert_eq!(first.text, "first-result");
    assert_eq!(second.text, "second-result");
    assert_eq!(third.text, "third-result");
    assert!(first.cold_start);
    assert!(!second.cold_start);
    assert!(!third.cold_start);
    assert_eq!(first.compute_backend, LocalAiComputeBackend::Cpu);
    assert_eq!(first.compute_device, None);
    assert_eq!(first.prompt_evaluation_duration_ms, 1);
    assert_eq!(first.generation_duration_ms, 1);
    assert!(first.tokens_per_second.is_finite());
    assert!(first.tokens_per_second > 0.0);

    let snapshot = control.snapshot();
    assert_eq!(snapshot.load_calls, 1);
    assert_eq!(snapshot.generation_order, ["first", "second", "third"]);
    assert_eq!(snapshot.maximum_active_generations, 1);
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Ready
    );
    assert_eq!(test.runtime.runtime_info().queued_request_count, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn streaming_events_are_ordered_and_include_the_completed_result() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [MockAction::Succeed(vec![
            "hel".to_string(),
            "lo".to_string(),
        ])],
    );
    let test = test_runtime(
        control,
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let mut handle = test.runtime.submit(request("stream")).unwrap();

    assert!(matches!(
        next_event(&mut handle).await,
        AiGenerationEvent::Queued { .. }
    ));
    assert!(matches!(
        next_event(&mut handle).await,
        AiGenerationEvent::Loading { .. }
    ));
    assert!(matches!(
        next_event(&mut handle).await,
        AiGenerationEvent::Started { .. }
    ));
    assert!(matches!(
        next_event(&mut handle).await,
        AiGenerationEvent::TextDelta { text, .. } if text == "hel"
    ));
    assert!(matches!(
        next_event(&mut handle).await,
        AiGenerationEvent::TextDelta { text, .. } if text == "lo"
    ));
    match next_event(&mut handle).await {
        AiGenerationEvent::Completed { result, .. } => {
            assert_eq!(result.text, "hello");
            assert_eq!(result.model_provenance, test_model_provenance());
            assert_eq!(result.prompt_version, HEALTH_CHECK_PROMPT_VERSION);
            assert_eq!(result.reasoning_mode, AiReasoningMode::NonThinking);
            assert_eq!(result.sampling_seed, None);
            assert!(result.cold_start);
            assert_eq!(result.compute_backend, LocalAiComputeBackend::Cpu);
            assert_eq!(result.compute_device, None);
            assert_eq!(result.prompt_evaluation_duration_ms, 1);
            assert_eq!(result.generation_duration_ms, 1);
            assert_eq!(result.prompt_tokens, 1);
            assert_eq!(result.completion_tokens, 5);
            assert!(result.tokens_per_second.is_finite());
            assert!(result.tokens_per_second > 0.0);
        }
        event => panic!("expected completed event, got {event:?}"),
    }
    let statuses: Vec<LocalAiRuntimeStatus> = lock_unpoisoned(&test.statuses)
        .iter()
        .map(|status| status.status)
        .collect();
    assert!(statuses.contains(&LocalAiRuntimeStatus::Loading));
    assert!(statuses.contains(&LocalAiRuntimeStatus::Generating));
    assert!(statuses.contains(&LocalAiRuntimeStatus::Ready));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_full_queue_rejects_without_leaking_request_state() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [
            MockAction::Block(vec!["one".to_string()]),
            MockAction::Succeed(vec!["two".to_string()]),
            MockAction::Succeed(vec!["three".to_string()]),
        ],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(2, IDLE_UNLOAD_TIMEOUT),
    );

    let first = test.runtime.submit(request("one")).unwrap();
    control.wait_for_generation_count(1);
    let second = test.runtime.submit(request("two")).unwrap();
    let third = test.runtime.submit(request("three")).unwrap();
    let error = submit_error(&test.runtime, "overflow");

    assert_eq!(error.code, "queue_full");
    assert_eq!(lock_unpoisoned(&test.runtime.shared.cancellations).len(), 3);

    control.release_one();
    assert!(result(first).await.is_ok());
    assert!(result(second).await.is_ok());
    assert!(result(third).await.is_ok());
    assert!(lock_unpoisoned(&test.runtime.shared.cancellations).is_empty());
    assert_eq!(test.runtime.runtime_info().queued_request_count, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn active_and_queued_cancellation_skip_work_and_allow_recovery() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [
            MockAction::WaitForCancellation,
            MockAction::Succeed(vec!["recovered".to_string()]),
        ],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let mut active = test.runtime.submit(request("active")).unwrap();
    control.wait_for_generation_count(1);
    let mut queued = test.runtime.submit(request("queued")).unwrap();
    test.runtime.cancel_request(&active.request_id).unwrap();
    test.runtime.cancel_request(&queued.request_id).unwrap();
    control.wake();

    wait_for_cancelled_event(&mut active).await;
    wait_for_cancelled_event(&mut queued).await;

    assert_eq!(result(active).await.unwrap_err().code, "cancelled");
    assert_eq!(result(queued).await.unwrap_err().code, "cancelled");

    let recovered = test.runtime.submit(request("recovery")).unwrap();
    assert_eq!(result(recovered).await.unwrap().text, "recovered");
    assert_eq!(control.snapshot().generation_order, ["active", "recovery"]);
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Ready
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn load_and_generation_failures_preserve_errors_and_recover() {
    let control = MockBackendControl::scripted(
        [Err(AiEngineError::model_load_failed()), Ok(())],
        [
            MockAction::Fail(AiEngineError::generation_failed("mock failure")),
            MockAction::Succeed(vec!["recovered".to_string()]),
        ],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let load_failure = test.runtime.submit(request("load-failure")).unwrap();
    assert_eq!(
        result(load_failure).await.unwrap_err().code,
        "model_load_failed"
    );
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Error
    );

    let generation_failure = test.runtime.submit(request("generation-failure")).unwrap();
    assert_eq!(
        result(generation_failure).await.unwrap_err().code,
        "generation_failed"
    );
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Error
    );

    let recovered = test.runtime.submit(request("recovery")).unwrap();
    assert_eq!(result(recovered).await.unwrap().text, "recovered");
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Ready
    );
    let snapshot = control.snapshot();
    assert_eq!(snapshot.load_calls, 2);
    assert_eq!(
        snapshot.generation_order,
        ["generation-failure", "recovery"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel_all_finishes_requests_before_unloading_and_blocks_submissions() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [
            MockAction::WaitForCancellation,
            MockAction::Succeed(vec!["queued".to_string()]),
        ],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let active = test.runtime.submit(request("active")).unwrap();
    control.wait_for_generation_count(1);
    let queued = test.runtime.submit(request("queued")).unwrap();
    test.runtime.cancel_all_and_unload().await.unwrap();

    assert_eq!(result(active).await.unwrap_err().code, "cancelled");
    assert_eq!(result(queued).await.unwrap_err().code, "cancelled");

    let snapshot = control.snapshot();
    assert_eq!(snapshot.unload_calls, 1);
    assert!(!snapshot.unloaded_while_generating);
    assert_eq!(snapshot.generation_order, ["active"]);
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Unloaded
    );
    assert_eq!(submit_error(&test.runtime, "blocked").code, "runtime_busy");

    test.runtime
        .set_selected_model(&test_model_provenance(), false);
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Unavailable
    );
    assert_eq!(
        submit_error(&test.runtime, "removed").code,
        "model_not_installed"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn idle_model_handoff_unloads_updates_identity_and_reenables_requests() {
    let control = MockBackendControl::scripted(
        [Ok(()), Ok(()), Ok(())],
        [
            MockAction::Succeed(vec!["4b".to_string()]),
            MockAction::Succeed(vec!["2b".to_string()]),
            MockAction::Succeed(vec!["9b".to_string()]),
        ],
    );
    let model_4b = SelectedModelIdentity {
        model_id: "qwen3.5-4b-q4-k-m".to_string(),
        model_revision: "4b-revision".to_string(),
        model_sha256: "4b-sha256".to_string(),
        quantization: TEST_MODEL_QUANTIZATION.to_string(),
        model_path: PathBuf::from("qwen-4b.gguf"),
    };
    let model_2b = SelectedModelIdentity {
        model_id: "qwen3.5-2b-q4-k-m".to_string(),
        model_revision: "2b-revision".to_string(),
        model_sha256: "2b-sha256".to_string(),
        quantization: TEST_MODEL_QUANTIZATION.to_string(),
        model_path: PathBuf::from("qwen-2b.gguf"),
    };
    let model_9b = SelectedModelIdentity {
        model_id: "qwen3.5-9b-q4-k-m".to_string(),
        model_revision: "9b-revision".to_string(),
        model_sha256: "9b-sha256".to_string(),
        quantization: TEST_MODEL_QUANTIZATION.to_string(),
        model_path: PathBuf::from("qwen-9b.gguf"),
    };
    let selected_model = Arc::new(Mutex::new(model_4b.clone()));
    let resolver_model = Arc::clone(&selected_model);
    let model_identity_resolver: ModelIdentityResolver =
        Arc::new(move || Ok(lock_unpoisoned(&resolver_model).clone()));
    let test = test_runtime_with_resolver(
        Arc::clone(&control),
        model_identity_resolver,
        model_4b.provenance(),
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let request_4b = test
        .runtime
        .submit(request("4b").bind(model_4b.provenance(), None))
        .unwrap();
    assert_eq!(request_4b.model_provenance, model_4b.provenance());
    assert!(result(request_4b).await.is_ok());
    test.runtime.unload_if_idle().await.unwrap();
    assert_eq!(control.snapshot().unload_calls, 1);
    assert_eq!(submit_error(&test.runtime, "blocked").code, "runtime_busy");

    *lock_unpoisoned(&selected_model) = model_2b.clone();
    test.runtime
        .set_selected_model(&model_2b.provenance(), true);
    let request_2b = test
        .runtime
        .submit(request("2b").bind(model_2b.provenance(), None))
        .unwrap();
    assert_eq!(request_2b.model_provenance, model_2b.provenance());
    assert!(result(request_2b).await.is_ok());

    test.runtime.unload_if_idle().await.unwrap();
    *lock_unpoisoned(&selected_model) = model_9b.clone();
    test.runtime
        .set_selected_model(&model_9b.provenance(), true);
    let request_9b = test
        .runtime
        .submit(request("9b").bind(model_9b.provenance(), None))
        .unwrap();
    assert_eq!(request_9b.model_provenance, model_9b.provenance());
    assert!(result(request_9b).await.is_ok());

    let runtime_info = test.runtime.runtime_info();
    assert_eq!(runtime_info.model_id, model_9b.model_id);
    assert_eq!(runtime_info.model_revision, model_9b.model_revision);
    assert_eq!(runtime_info.status, LocalAiRuntimeStatus::Ready);

    let snapshot = control.snapshot();
    assert_eq!(
        snapshot.loaded_model_paths,
        [
            model_4b.model_path.clone(),
            model_2b.model_path.clone(),
            model_9b.model_path.clone(),
        ]
    );
    assert_eq!(
        snapshot.lifecycle_events,
        [
            format!("load:{}", model_4b.model_path.display()),
            "unload".to_string(),
            format!("load:{}", model_2b.model_path.display()),
            "unload".to_string(),
            format!("load:{}", model_9b.model_path.display()),
        ]
    );
    assert_eq!(snapshot.maximum_loaded_model_count, 1);
    let statuses = lock_unpoisoned(&test.statuses);
    assert!(statuses.iter().any(|status| {
        status.model_id == model_2b.model_id && status.model_revision == model_2b.model_revision
    }));
    assert!(statuses.iter().any(|status| {
        status.model_id == model_9b.model_id && status.model_revision == model_9b.model_revision
    }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn request_identity_mismatch_fails_before_loading_a_model() {
    let control = MockBackendControl::scripted([], []);
    let resolved_model = SelectedModelIdentity {
        model_id: "resolved-model".to_string(),
        model_revision: "resolved-revision".to_string(),
        model_sha256: "resolved-sha256".to_string(),
        quantization: TEST_MODEL_QUANTIZATION.to_string(),
        model_path: PathBuf::from("resolved.gguf"),
    };
    let model_identity_resolver: ModelIdentityResolver =
        Arc::new(move || Ok(resolved_model.clone()));
    let accepted_model = ModelProvenance {
        model_id: "accepted-model".to_string(),
        model_revision: "accepted-revision".to_string(),
        model_sha256: "accepted-sha256".to_string(),
        quantization: TEST_MODEL_QUANTIZATION.to_string(),
    };
    let test = test_runtime_with_resolver(
        Arc::clone(&control),
        model_identity_resolver,
        accepted_model.clone(),
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let handle = test
        .runtime
        .submit(request("mismatch").bind(accepted_model.clone(), None))
        .unwrap();
    assert_eq!(handle.model_provenance, accepted_model);
    assert_eq!(
        result(handle).await.unwrap_err().code,
        "model_selection_changed"
    );
    assert_eq!(control.snapshot().load_calls, 0);
}

#[test]
fn unbound_and_stale_workflow_requests_are_rejected_at_submission() {
    let control = MockBackendControl::scripted([], []);
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let mut unbound = request("unbound");
    unbound.execution = None;
    let unbound_error = match test.runtime.submit(unbound) {
        Ok(_) => panic!("unbound request should be rejected"),
        Err(error) => error,
    };
    assert_eq!(unbound_error.code, "invalid_request");

    let workflow_model = test.runtime.model_provenance_snapshot().unwrap();
    let replacement = ModelProvenance {
        model_id: "replacement-model".into(),
        model_revision: "replacement-revision".into(),
        model_sha256: "replacement-sha256".into(),
        quantization: TEST_MODEL_QUANTIZATION.into(),
    };
    test.runtime.set_selected_model(&replacement, true);
    let stale_request = request("stale-workflow").bind(workflow_model, Some(42));
    let stale_error = match test.runtime.submit(stale_request) {
        Ok(_) => panic!("stale workflow request should be rejected"),
        Err(error) => error,
    };
    assert_eq!(stale_error.code, "model_selection_changed");
    assert_eq!(control.snapshot().load_calls, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn busy_model_handoff_rejects_without_cancelling_or_unloading() {
    let control = MockBackendControl::scripted([Ok(())], [MockAction::WaitForCancellation]);
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );
    let active = test.runtime.submit(request("active")).unwrap();
    control.wait_for_generation_count(1);

    let error = test.runtime.unload_if_idle().await.unwrap_err();
    assert_eq!(error.code, "runtime_busy");
    assert_eq!(control.snapshot().unload_calls, 0);
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Generating
    );

    test.runtime.cancel_request(&active.request_id).unwrap();
    assert_eq!(result(active).await.unwrap_err().code, "cancelled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn idle_timeout_unloads_the_model() {
    let control =
        MockBackendControl::scripted([Ok(())], [MockAction::Succeed(vec!["done".to_string()])]);
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, Duration::from_millis(20)),
    );

    let handle = test.runtime.submit(request("idle")).unwrap();
    assert!(result(handle).await.is_ok());

    control.wait_for_unload_count(1);
    wait_for_runtime_status(&test.runtime, LocalAiRuntimeStatus::Unloaded).await;
    assert_eq!(
        test.runtime.runtime_info().status,
        LocalAiRuntimeStatus::Unloaded
    );
    assert_eq!(test.runtime.runtime_info().loaded_at, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_cancels_pending_work_unloads_and_joins_the_worker() {
    let control = MockBackendControl::scripted(
        [Ok(())],
        [
            MockAction::WaitForCancellation,
            MockAction::Succeed(vec!["queued".to_string()]),
        ],
    );
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let active = test.runtime.submit(request("active")).unwrap();
    control.wait_for_generation_count(1);
    let queued = test.runtime.submit(request("queued")).unwrap();
    test.runtime.shutdown();

    assert_eq!(result(active).await.unwrap_err().code, "cancelled");
    assert_eq!(result(queued).await.unwrap_err().code, "cancelled");

    let snapshot = control.snapshot();
    assert_eq!(snapshot.unload_calls, 1);
    assert!(!snapshot.unloaded_while_generating);
    assert_eq!(snapshot.generation_order, ["active"]);
    assert_eq!(
        submit_error(&test.runtime, "after-shutdown").code,
        "runtime_busy"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_the_runtime_unloads_the_loaded_model_once() {
    let control =
        MockBackendControl::scripted([Ok(())], [MockAction::Succeed(vec!["done".to_string()])]);
    let test = test_runtime(
        Arc::clone(&control),
        true,
        test_config(REQUEST_QUEUE_CAPACITY, IDLE_UNLOAD_TIMEOUT),
    );

    let handle = test.runtime.submit(request("drop")).unwrap();
    assert!(result(handle).await.is_ok());

    drop(test);
    assert_eq!(control.snapshot().unload_calls, 1);
}

#[test]
fn backend_initialization_failure_keeps_the_worker_available_for_errors() {
    let model_identity_resolver: ModelIdentityResolver = Arc::new(|| Ok(selected_test_model()));
    let status_emitter: RuntimeStatusEmitter = Arc::new(|_| {});
    let backend_factory: InferenceBackendFactory =
        Box::new(|_| Err(AiEngineError::model_load_failed()));
    let runtime = LocalAiState::new_with_dependencies_for_model(
        model_identity_resolver,
        status_emitter,
        backend_factory,
        LocalAiRuntimeConfig::default(),
        test_model_provenance(),
    )
    .unwrap();
    let tokio_runtime = tokio::runtime::Runtime::new().unwrap();

    let handle = runtime.submit(request("initialization-failure")).unwrap();
    let error = tokio_runtime.block_on(result(handle)).unwrap_err();
    assert_eq!(error.code, "model_load_failed");
    assert_eq!(runtime.runtime_info().status, LocalAiRuntimeStatus::Error);
}

fn run_real_model_health_check(path: &Path) {
    let mut backend = LlamaCppBackend::new(
        true,
        BackendModulePaths {
            cpu: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target/local-ai-native/backends/cpu"),
            vulkan: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target/local-ai-native/backends/vulkan"),
        },
    )
    .expect("llama.cpp backend should initialize");
    backend
        .load_model(path)
        .expect("the configured GGUF model should load");

    let mut request = build_health_check_request_v1().bind(test_model_provenance(), None);
    request.request_id = Uuid::new_v4().to_string();
    let (event_sender, _event_receiver) = tokio_mpsc::unbounded_channel();
    let result = backend
        .generate(&request, &CancellationToken::new(), &event_sender)
        .expect("the configured GGUF model should generate a response");

    assert!(!result.text.trim().is_empty());

    let mut structured_request = build_analysis_request_v1(&analysis_prompt_input())
        .expect("the analysis prompt should serialize")
        .bind(test_model_provenance(), None);
    structured_request.request_id = Uuid::new_v4().to_string();
    let structured_result = backend
        .generate(
            &structured_request,
            &CancellationToken::new(),
            &event_sender,
        )
        .expect("the configured GGUF model should generate structured output");
    parse_analysis_output_v1(&structured_result.text)
        .expect("the grammar-constrained response should match analysis.v1");
}

#[test]
#[ignore = "requires SIM_TELEMETRY_MODEL_PATH to point to a real GGUF model"]
fn real_model_health_check() {
    let path = std::env::var("SIM_TELEMETRY_MODEL_PATH")
        .expect("SIM_TELEMETRY_MODEL_PATH must be set for this ignored test");
    run_real_model_health_check(Path::new(&path));
}

#[test]
#[ignore = "requires the 2B, 4B and 9B SIM_TELEMETRY_MODEL_*_PATH variables"]
fn real_catalogue_models_health_check() {
    const MODEL_PATH_VARIABLES: [(&str, &str); 3] = [
        ("qwen3.5-2b-q4-k-m", "SIM_TELEMETRY_MODEL_2B_PATH"),
        ("qwen3.5-4b-q4-k-m", "SIM_TELEMETRY_MODEL_4B_PATH"),
        ("qwen3.5-9b-q4-k-m", "SIM_TELEMETRY_MODEL_9B_PATH"),
    ];

    for model in model_catalog() {
        let environment_variable = MODEL_PATH_VARIABLES
            .iter()
            .find_map(|(model_id, variable)| (*model_id == model.id).then_some(*variable))
            .expect("every catalogue model must have a smoke-test path variable");
        let path = PathBuf::from(std::env::var(environment_variable).unwrap_or_else(|_| {
            panic!("{environment_variable} must be set for this ignored test")
        }));

        assert!(
            path.is_file(),
            "{} must point to an existing GGUF file",
            environment_variable
        );
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some(model.file_name),
            "{} must point to the pinned {} artifact",
            environment_variable,
            model.display_name
        );
        eprintln!(
            "Running real-model smoke test for {} ({})",
            model.id,
            path.display()
        );
        run_real_model_health_check(&path);
    }
}
