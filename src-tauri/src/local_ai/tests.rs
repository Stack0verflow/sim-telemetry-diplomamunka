use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Condvar},
};

use super::*;

const TEST_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
enum MockAction {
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
    generation_order: Vec<String>,
    unload_calls: usize,
    active_generations: usize,
    maximum_active_generations: usize,
    release_permits: usize,
    unloaded_while_generating: bool,
}

#[derive(Debug, Clone)]
struct MockBackendSnapshot {
    load_calls: usize,
    generation_order: Vec<String>,
    unload_calls: usize,
    maximum_active_generations: usize,
    unloaded_while_generating: bool,
}

#[derive(Default)]
struct MockBackendControl {
    state: Mutex<MockBackendState>,
    changed: Condvar,
}

impl MockBackendControl {
    /** Creates a new `MockBackendControl` with the specified scripted load results and actions. */
    fn scripted(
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
    fn wake(&self) {
        self.changed.notify_all();
    }

    /** Waits until the number of generations reaches the expected count. */
    fn wait_for_generation_count(&self, expected: usize) {
        self.wait_until(|state| state.generation_order.len() >= expected);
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

        AiGenerationResult {
            completion_tokens: u32::try_from(text.chars().count()).unwrap_or(u32::MAX),
            text,
            prompt_tokens: 1,
            load_duration_ms: 0,
            generation_duration_ms: 0,
        }
    }
}

impl InferenceBackend for MockInferenceBackend {
    fn is_model_loaded(&self) -> bool {
        self.model_loaded
    }

    /** Loads the model from the specified path. */
    fn load_model(&mut self, _model_path: &Path) -> Result<(), AiEngineError> {
        let result = {
            let mut state = lock_unpoisoned(&self.control.state);
            state.load_calls += 1;
            let result = state.load_results.pop_front().unwrap_or(Ok(()));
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
    let model_path_resolver: ModelPathResolver = if model_available {
        Arc::new(|| Ok(PathBuf::from("mock-model.gguf")))
    } else {
        Arc::new(|| Err(AiEngineError::model_not_installed()))
    };

    let statuses = Arc::new(Mutex::new(Vec::new()));
    let emitted_statuses = Arc::clone(&statuses);
    let status_emitter: RuntimeStatusEmitter = Arc::new(move |status| {
        lock_unpoisoned(&emitted_statuses).push(status.clone());
    });

    let backend_factory: InferenceBackendFactory = Box::new(move || {
        Ok(Box::new(MockInferenceBackend::new(control)) as Box<dyn InferenceBackend>)
    });

    let runtime = LocalAiState::new_with_dependencies(
        model_path_resolver,
        status_emitter,
        backend_factory,
        config,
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

/** Creates a new AI generation request with the specified label. */
fn request(label: &str) -> AiGenerationRequest {
    AiGenerationRequest {
        request_id: String::new(),
        purpose: AiPurpose::HealthCheck,
        messages: vec![AiMessage {
            role: AiRole::User,
            content: label.to_string(),
        }],
        reasoning_mode: AiReasoningMode::NonThinking,
        response_format: AiResponseFormat::Text,
        maximum_output_tokens: 32,
    }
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

    assert_eq!(result(first).await.unwrap().text, "first-result");
    assert_eq!(result(second).await.unwrap().text, "second-result");
    assert_eq!(result(third).await.unwrap().text, "third-result");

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
    assert!(matches!(
        next_event(&mut handle).await,
        AiGenerationEvent::Completed { result, .. } if result.text == "hello"
    ));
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

    test.runtime.set_model_available(false);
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
    let model_path_resolver: ModelPathResolver = Arc::new(|| Ok(PathBuf::from("mock-model.gguf")));
    let status_emitter: RuntimeStatusEmitter = Arc::new(|_| {});
    let backend_factory: InferenceBackendFactory =
        Box::new(|| Err(AiEngineError::model_load_failed()));
    let runtime = LocalAiState::new_with_dependencies(
        model_path_resolver,
        status_emitter,
        backend_factory,
        LocalAiRuntimeConfig::default(),
    )
    .unwrap();
    let tokio_runtime = tokio::runtime::Runtime::new().unwrap();

    let handle = runtime.submit(request("initialization-failure")).unwrap();
    let error = tokio_runtime.block_on(result(handle)).unwrap_err();
    assert_eq!(error.code, "model_load_failed");
    assert_eq!(runtime.runtime_info().status, LocalAiRuntimeStatus::Error);
}

#[test]
#[ignore = "requires SIM_TELEMETRY_MODEL_PATH to point to a real GGUF model"]
fn real_model_health_check() {
    let path = std::env::var("SIM_TELEMETRY_MODEL_PATH")
        .expect("SIM_TELEMETRY_MODEL_PATH must be set for this ignored test");
    let mut backend = LlamaCppBackend::new().expect("llama.cpp backend should initialize");
    backend
        .load_model(Path::new(&path))
        .expect("the configured GGUF model should load");

    let mut request = health_check_request();
    request.request_id = Uuid::new_v4().to_string();
    let (event_sender, _event_receiver) = tokio_mpsc::unbounded_channel();
    let result = backend
        .generate(&request, &CancellationToken::new(), &event_sender)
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
    let structured_result = backend
        .generate(
            &structured_request,
            &CancellationToken::new(),
            &event_sender,
        )
        .expect("the configured GGUF model should generate structured output");
    let structured_json: Value = serde_json::from_str(&structured_result.text)
        .expect("the grammar-constrained response should be valid JSON");

    assert!(structured_json.get("ok").is_some_and(Value::is_boolean));
}
