use std::sync::{Arc, Mutex};

use chrono::Local;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{ipc::Channel, AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::local_ai::prompts::{
    build_chat_grounded_request_v2, build_chat_query_planner_request_v2, build_chat_request_v1,
    build_chat_router_request_v2, build_chat_thinking_request_v1, parse_chat_query_output_v2,
    parse_chat_router_output_v2, ChatDatasetV2, ChatGroundedPromptInputV2, ChatPromptInputV1,
    ChatQueryIntentV2, ChatQueryPlannerPromptInputV2, ChatRouterPromptInputV2,
    ChatRouterSelectionV2, ChatStructuredQueryV2, ChatToolResult, ChatTurnRoleV1, ChatTurnV1,
};
use crate::local_ai::{AiEngineError, AiGenerationEvent, AiGenerationRequest, LocalAiState};
use crate::local_model::ModelProvenance;
use crate::query::{ai_data, ai_telemetry};

/** Maximum number of characters allowed in a user message input. */
const MAX_USER_MESSAGE_CHARS: usize = 4000;
/** Maximum number of characters allowed in the prompt data. */
const MAX_PROMPT_DATA_CHARS: usize = 18000;
/** Maximum number of characters allowed in a tool result. */
const MAX_TOOL_RESULT_CHARS: usize = 12000;
/** Maximum number of iterations allowed for tool selection. */
const MAX_TOOL_SELECTION_ITERATIONS: usize = 3;

#[derive(Debug, Clone)]
struct ActiveChatWorkflow {
    workflow_id: String,
    cancellation: CancellationToken,
    runtime_request_id: Option<String>,
}

#[derive(Default)]
pub struct AiChatState {
    active: Mutex<Option<ActiveChatWorkflow>>,
}

impl AiChatState {
    /**
     * Starts a new AI chat workflow.
     *
     * # Returns
     * A tuple containing the workflow ID and the cancellation token for the new workflow.
     *
     * # Throws
     * An `AiEngineError` if another AI chat response is already in progress.
     */
    fn start(&self) -> Result<(String, CancellationToken), AiEngineError> {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if active.is_some() {
            return Err(AiEngineError::new(
                "chat_busy",
                "Another AI chat response is already in progress.",
                true,
            ));
        }

        let workflow_id = Uuid::new_v4().to_string();
        let cancellation = CancellationToken::new();
        *active = Some(ActiveChatWorkflow {
            workflow_id: workflow_id.clone(),
            cancellation: cancellation.clone(),
            runtime_request_id: None,
        });

        Ok((workflow_id, cancellation))
    }

    /**
     * Sets the runtime request ID for the specified workflow.
     *
     * # Returns
     * `true` if the workflow was found and updated, `false` otherwise.
     */
    fn set_runtime_request(&self, workflow_id: &str, request_id: Option<String>) -> bool {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let Some(workflow) = active.as_mut() else {
            return false;
        };
        if workflow.workflow_id != workflow_id {
            return false;
        }
        workflow.runtime_request_id = request_id;

        true
    }

    /**
     * Cancels the specified workflow.
     *
     * # Returns
     * The runtime request ID of the cancelled workflow, or `None` if it was not found.
     */
    fn cancel(&self, workflow_id: &str) -> Option<String> {
        let active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let workflow = active.as_ref()?;
        if workflow.workflow_id != workflow_id {
            return None;
        }
        workflow.cancellation.cancel();

        workflow.runtime_request_id.clone()
    }

    /**
     * Marks the specified workflow as finished and removes it from the active state.
     *
     * Returns whether cancellation won the race with completion, or `None` when the
     * workflow ID is stale.
     */
    fn finish(&self, workflow_id: &str) -> Option<bool> {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let workflow = active
            .as_ref()
            .filter(|workflow| workflow.workflow_id == workflow_id)?;
        let cancelled = workflow.cancellation.is_cancelled();
        *active = None;

        Some(cancelled)
    }
}

pub struct AiChatDataState {
    connection: Arc<Mutex<Connection>>,
}

impl AiChatDataState {
    pub fn new(connection: Connection) -> Self {
        Self {
            connection: Arc::new(Mutex::new(connection)),
        }
    }
}

/**
 * Represents the status of an AI chat workflow.
 *
 * # Variants
 * - `Routing`: The workflow is deciding what info or action to take.
 * - `Queued`: The workflow is queued for processing.
 * - `Loading`: The workflow is loading necessary resources.
 * - `RetrievingData`: The workflow is retrieving data.
 * - `Thinking`: The workflow is processing and generating a response.
 * - `Responding`: The workflow is sending the response.
 */
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AiChatWorkflowStatus {
    Routing,
    Queued,
    Loading,
    RetrievingData,
    Thinking,
    Responding,
}

/**
 * Represents an event in the AI chat workflow.
 *
 * # Variants
 * - `Status`: Reports a change in the workflow status.
 * - `TextDelta`: Streams a fragment of the AI's final response.
 * - `Completed`: Indicates that the workflow has completed successfully.
 * - `Cancelled`: Indicates that the workflow was cancelled.
 * - `Error`: Reports that the workflow encountered an error.
 */
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum AiChatEvent {
    Status {
        workflow_id: String,
        status: AiChatWorkflowStatus,
    },
    TextDelta {
        workflow_id: String,
        text: String,
    },
    Completed {
        workflow_id: String,
        text: String,
        grounded: bool,
        thinking_mode: bool,
    },
    Cancelled {
        workflow_id: String,
    },
    Error {
        workflow_id: String,
        error: AiEngineError,
    },
}

#[derive(Debug)]
enum WorkflowEnd {
    Cancelled,
    Error(AiEngineError),
}

impl From<AiEngineError> for WorkflowEnd {
    fn from(error: AiEngineError) -> Self {
        if error.code == "cancelled" {
            Self::Cancelled
        } else {
            Self::Error(error)
        }
    }
}

/**
 * Sends a message to the AI chat workflow and handles the response.
 *
 * # Arguments
 * * `app_handle` - The Tauri application handle.
 * * `state` - The application state containing the database connection.
 * * `chat_state` - The current chat state.
 * * `turns` - The chat history to send to the AI.
 * * `thinking_mode` - Whether the AI should operate in thinking mode or not.
 * * `on_event` - The channel to send workflow events to.
 *
 * # Returns
 * The workflow ID if the message was successfully sent, or an error if the process failed.
 */
#[tauri::command]
pub fn send_ai_chat_message(
    app_handle: AppHandle,
    data_state: State<'_, AiChatDataState>,
    chat_state: State<'_, AiChatState>,
    turns: Vec<ChatTurnV1>,
    thinking_mode: bool,
    on_event: Channel<AiChatEvent>,
) -> Result<String, AiEngineError> {
    let turns = validate_chat_history(turns)?;
    let (workflow_id, cancellation) = chat_state.start()?;
    let db_connection = Arc::clone(&data_state.connection);
    let task_workflow_id = workflow_id.clone();

    tauri::async_runtime::spawn(async move {
        let ai_state = app_handle.state::<LocalAiState>();
        let chat_state = app_handle.state::<AiChatState>();
        run_chat_task(
            &app_handle,
            ai_state.inner(),
            chat_state.inner(),
            &db_connection,
            task_workflow_id,
            cancellation,
            turns,
            thinking_mode,
            &on_event,
        )
        .await;
    });

    Ok(workflow_id)
}

/** Runs a complete chat task and emits exactly one terminal event. */
async fn run_chat_task(
    app_handle: &AppHandle,
    ai_state: &LocalAiState,
    chat_state: &AiChatState,
    db_connection: &Arc<Mutex<Connection>>,
    workflow_id: String,
    cancellation: CancellationToken,
    turns: Vec<ChatTurnV1>,
    thinking_mode: bool,
    on_event: &Channel<AiChatEvent>,
) {
    let result = run_chat_workflow(
        Some(app_handle),
        ai_state,
        chat_state,
        db_connection,
        &workflow_id,
        cancellation,
        turns,
        thinking_mode,
        on_event,
    )
    .await;

    let Some(cancelled) = chat_state.finish(&workflow_id) else {
        return;
    };
    let result = if cancelled {
        Err(WorkflowEnd::Cancelled)
    } else {
        result
    };

    match result {
        Ok((text, grounded)) => {
            tracing::info!(
                workflow_id = %workflow_id,
                grounded,
                thinking_mode,
                "AI chat workflow completed"
            );
            let _ = on_event.send(AiChatEvent::Completed {
                workflow_id,
                text,
                grounded,
                thinking_mode,
            });
        }
        Err(WorkflowEnd::Cancelled) => {
            tracing::info!(
                workflow_id = %workflow_id,
                "AI chat workflow cancelled"
            );
            let _ = on_event.send(AiChatEvent::Cancelled { workflow_id });
        }
        Err(WorkflowEnd::Error(error)) => {
            tracing::warn!(
                workflow_id = %workflow_id,
                error_code = %error.code,
                error = %error.message,
                "AI chat workflow failed"
            );
            let _ = on_event.send(AiChatEvent::Error { workflow_id, error });
        }
    }
}

/**
 * Cancels an ongoing AI chat generation workflow.
 *
 * # Arguments
 * * `workflow_id` - The ID of the workflow to cancel.
 * * `chat_state` - The current chat state.
 * * `ai_state` - The local AI state.
 *
 * # Returns
 * `Ok(())` if the cancellation was successful or if the workflow was not found,
 * or an error if the process failed.
 */
#[tauri::command]
pub fn cancel_ai_chat_generation(
    workflow_id: String,
    chat_state: State<'_, AiChatState>,
    ai_state: State<'_, LocalAiState>,
) -> Result<(), AiEngineError> {
    if let Some(runtime_request_id) = chat_state.cancel(&workflow_id) {
        match ai_state.cancel_request(&runtime_request_id) {
            Ok(()) => {}
            Err(error) if error.code == "request_not_found" => {}
            Err(error) => return Err(error),
        }
    }

    Ok(())
}

/**
 * Executes the chat workflow, including tool selection, data retrieval and
 * final response generation.
 *
 * # Returns
 * A tuple containing the final response text and a boolean indicating whether the
 * response is grounded or not. Grounded means it relies on retrieved tool data.
 */
async fn run_chat_workflow(
    app_handle: Option<&AppHandle>,
    ai_state: &LocalAiState,
    chat_state: &AiChatState,
    db_connection: &Arc<Mutex<Connection>>,
    workflow_id: &str,
    cancellation: CancellationToken,
    turns: Vec<ChatTurnV1>,
    thinking_mode: bool,
    on_event: &Channel<AiChatEvent>,
) -> Result<(String, bool), WorkflowEnd> {
    let expected_model = ai_state.model_provenance_snapshot()?;
    let current_time_local = Local::now().to_rfc3339();
    send_event(
        on_event,
        &cancellation,
        AiChatEvent::Status {
            workflow_id: workflow_id.to_string(),
            status: AiChatWorkflowStatus::Routing,
        },
    )?;

    let mut tool_results = Vec::new();
    let mut tool_execution_count = 0;
    while tool_execution_count < MAX_TOOL_SELECTION_ITERATIONS {
        ensure_not_cancelled(&cancellation)?;
        let (prompt_turns, prompt_results) =
            prompt_context_within_budget(&turns, &tool_results, &current_time_local);
        let selection_request = build_chat_router_request_v2(&ChatRouterPromptInputV2 {
            current_time_local: current_time_local.clone(),
            turns: prompt_turns,
            tool_results: prompt_results,
        })?;
        let selection_text = run_model_request(
            ai_state,
            chat_state,
            workflow_id,
            &cancellation,
            on_event,
            selection_request,
            &expected_model,
            RequestVisibility::Selection,
        )
        .await?;
        let selection = parse_chat_router_output_v2(&selection_text)?;
        if matches!(selection, ChatRouterSelectionV2::Respond {}) {
            break;
        }

        if let ChatRouterSelectionV2::QueryUserData { dataset, intent } = selection.clone() {
            if intent == ChatQueryIntentV2::Compare {
                let mut comparison_ids = explicit_comparison_ids(&turns);
                if comparison_ids.len() < 2 {
                    comparison_ids = comparison_ids_from_results(&tool_results, dataset);
                }
                if comparison_ids.len() < 2 {
                    let discovery_dataset = comparison_discovery_dataset(dataset);
                    let mut discovery_query = plan_v2_query(
                        ai_state,
                        chat_state,
                        workflow_id,
                        &cancellation,
                        on_event,
                        &current_time_local,
                        &turns,
                        &tool_results,
                        &expected_model,
                        discovery_dataset,
                        ChatQueryIntentV2::Rows,
                        vec![],
                    )
                    .await?;
                    prepare_comparison_discovery(discovery_dataset, &mut discovery_query)?;
                    send_retrieving_status(on_event, &cancellation, workflow_id)?;
                    let result = execute_v2_tool(
                        app_handle,
                        db_connection,
                        ChatRouterSelectionV2::QueryUserData {
                            dataset: discovery_dataset,
                            intent: ChatQueryIntentV2::Rows,
                        },
                        Some((discovery_dataset, discovery_query)),
                        &cancellation,
                    )
                    .await?;
                    tool_execution_count += 1;
                    comparison_ids = comparison_ids_from_result(&result, discovery_dataset);
                    tool_results.push(result);
                }

                if comparison_ids.len() == 2 && tool_execution_count < MAX_TOOL_SELECTION_ITERATIONS
                {
                    let mut comparison_query = plan_v2_query(
                        ai_state,
                        chat_state,
                        workflow_id,
                        &cancellation,
                        on_event,
                        &current_time_local,
                        &turns,
                        &tool_results,
                        &expected_model,
                        dataset,
                        ChatQueryIntentV2::Compare,
                        comparison_ids.clone(),
                    )
                    .await?;
                    bind_comparison_ids(&mut comparison_query, &comparison_ids)?;
                    send_retrieving_status(on_event, &cancellation, workflow_id)?;
                    let result = execute_v2_tool(
                        app_handle,
                        db_connection,
                        selection,
                        Some((dataset, comparison_query)),
                        &cancellation,
                    )
                    .await?;
                    tool_results.push(result);
                }
                break;
            }

            let query = plan_v2_query(
                ai_state,
                chat_state,
                workflow_id,
                &cancellation,
                on_event,
                &current_time_local,
                &turns,
                &tool_results,
                &expected_model,
                dataset,
                intent,
                vec![],
            )
            .await?;
            send_retrieving_status(on_event, &cancellation, workflow_id)?;
            let result = execute_v2_tool(
                app_handle,
                db_connection,
                selection,
                Some((dataset, query)),
                &cancellation,
            )
            .await?;
            tool_execution_count += 1;
            tool_results.push(result);
            continue;
        }

        send_retrieving_status(on_event, &cancellation, workflow_id)?;
        let result =
            execute_v2_tool(app_handle, db_connection, selection, None, &cancellation).await?;
        tool_execution_count += 1;
        tool_results.push(result);
    }

    ensure_not_cancelled(&cancellation)?;
    let is_grounded = !tool_results.is_empty();
    let final_tool_results = tool_results_for_final_answer(&tool_results);
    let (prompt_turns, prompt_results) =
        prompt_context_within_budget(&turns, &final_tool_results, &current_time_local);
    let final_request = if is_grounded {
        build_chat_grounded_request_v2(
            &ChatGroundedPromptInputV2 {
                current_time_local,
                turns: prompt_turns,
                tool_results: prompt_results,
            },
            thinking_mode,
        )?
    } else if thinking_mode {
        build_chat_thinking_request_v1(ChatPromptInputV1 {
            turns: prompt_turns,
        })
    } else {
        build_chat_request_v1(ChatPromptInputV1 {
            turns: prompt_turns,
        })
    };

    let text = run_model_request(
        ai_state,
        chat_state,
        workflow_id,
        &cancellation,
        on_event,
        final_request,
        &expected_model,
        RequestVisibility::Final { thinking_mode },
    )
    .await?;

    ensure_not_cancelled(&cancellation)?;
    if text.trim().is_empty() {
        return Err(WorkflowEnd::Error(AiEngineError::new(
            "generation_failed",
            "The local AI model returned an empty response.",
            true,
        )));
    }

    Ok((text, is_grounded))
}

/**
 * Builds and parses a dataset planner request whose schema exposes one query mode.
 *
 * # Returns
 * The generated query plan if the request matches the intended query mode.
 */
#[allow(clippy::too_many_arguments)]
async fn plan_v2_query(
    ai_state: &LocalAiState,
    chat_state: &AiChatState,
    workflow_id: &str,
    cancellation: &CancellationToken,
    on_event: &Channel<AiChatEvent>,
    current_time_local: &str,
    turns: &[ChatTurnV1],
    tool_results: &[ChatToolResult],
    expected_model: &ModelProvenance,
    dataset: ChatDatasetV2,
    intent: ChatQueryIntentV2,
    comparison_ids: Vec<String>,
) -> Result<ChatStructuredQueryV2, WorkflowEnd> {
    let (fields, numeric_fields, time_fields) = ai_data::dataset_catalog(dataset);
    let (prompt_turns, prompt_results) =
        prompt_context_within_budget(turns, tool_results, current_time_local);
    let request = build_chat_query_planner_request_v2(
        &ChatQueryPlannerPromptInputV2 {
            current_time_local: current_time_local.to_string(),
            dataset,
            intent,
            comparison_ids,
            turns: prompt_turns,
            tool_results: prompt_results,
        },
        fields,
        numeric_fields,
        time_fields,
    )?;
    let text = run_model_request(
        ai_state,
        chat_state,
        workflow_id,
        cancellation,
        on_event,
        request,
        expected_model,
        RequestVisibility::Selection,
    )
    .await?;
    let query = parse_chat_query_output_v2(&text)?;
    let mode_matches = matches!(
        (&intent, &query),
        (ChatQueryIntentV2::Rows, ChatStructuredQueryV2::Rows { .. })
            | (
                ChatQueryIntentV2::Aggregate,
                ChatStructuredQueryV2::Aggregate { .. }
            )
            | (
                ChatQueryIntentV2::Compare,
                ChatStructuredQueryV2::Compare { .. }
            )
    );
    if !mode_matches {
        return Err(WorkflowEnd::Error(AiEngineError::new(
            "invalid_query_plan",
            "The generated query did not match the routed intent.",
            true,
        )));
    }

    Ok(query)
}

/** Emits the data-retrieval workflow status before a bounded tool execution. */
fn send_retrieving_status(
    on_event: &Channel<AiChatEvent>,
    cancellation: &CancellationToken,
    workflow_id: &str,
) -> Result<(), WorkflowEnd> {
    send_event(
        on_event,
        cancellation,
        AiChatEvent::Status {
            workflow_id: workflow_id.to_string(),
            status: AiChatWorkflowStatus::RetrievingData,
        },
    )
}

/** Returns up to two UUIDs explicitly present in the latest user request. */
fn explicit_comparison_ids(turns: &[ChatTurnV1]) -> Vec<String> {
    let Some(content) = turns
        .iter()
        .rev()
        .find(|turn| turn.role == ChatTurnRoleV1::User)
        .map(|turn| turn.content.as_str())
    else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for candidate in
        content.split(|character: char| !(character.is_ascii_hexdigit() || character == '-'))
    {
        if let Ok(id) = Uuid::parse_str(candidate) {
            let id = id.to_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
            if ids.len() == 2 {
                break;
            }
        }
    }

    ids
}

/** Returns the first two discovered IDs from successful results for this dataset. */
fn comparison_ids_from_results(results: &[ChatToolResult], dataset: ChatDatasetV2) -> Vec<String> {
    results
        .iter()
        .rev()
        .map(|result| comparison_ids_from_result(result, dataset))
        .find(|ids| ids.len() == 2)
        .unwrap_or_default()
}

/** Extracts at most two dataset identity values from a successful rows result. */
fn comparison_ids_from_result(result: &ChatToolResult, dataset: ChatDatasetV2) -> Vec<String> {
    if result.result.get("ok").and_then(Value::as_bool) != Some(true) {
        return Vec::new();
    }

    let expected_dataset = serde_json::to_value(dataset)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string));
    if result
        .result
        .pointer("/data/dataset")
        .and_then(Value::as_str)
        != expected_dataset.as_deref()
    {
        return Vec::new();
    }

    let id_field = ai_data::dataset_id_field(dataset);
    let Some(rows) = result
        .result
        .pointer("/data/rows")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for row in rows {
        let Some(id) = row.get(id_field).and_then(Value::as_str) else {
            continue;
        };
        if !ids.iter().any(|value| value == id) {
            ids.push(id.to_string());
        }
        if ids.len() == 2 {
            break;
        }
    }

    ids
}

/** Forces a comparison-discovery rows plan to return two identity-bearing records. */
fn prepare_comparison_discovery(
    dataset: ChatDatasetV2,
    query: &mut ChatStructuredQueryV2,
) -> Result<(), WorkflowEnd> {
    let ChatStructuredQueryV2::Rows {
        fields,
        limit,
        offset,
        ..
    } = query
    else {
        return Err(WorkflowEnd::Error(AiEngineError::new(
            "invalid_query_plan",
            "Comparison discovery requires a rows query.",
            true,
        )));
    };
    let id_field = ai_data::dataset_id_field(dataset);
    if !fields.iter().any(|field| field == id_field) {
        if fields.len() >= 12 {
            fields.pop();
        }
        fields.insert(0, id_field.to_string());
    }
    *limit = 2;
    *offset = 0;

    Ok(())
}

/** Uses the owning record dataset when comparison values have multiple rows per ID. */
fn comparison_discovery_dataset(dataset: ChatDatasetV2) -> ChatDatasetV2 {
    match dataset {
        ChatDatasetV2::AnalysisMetrics | ChatDatasetV2::AnalysisFeedback => ChatDatasetV2::Sessions,
        ChatDatasetV2::SetupValues => ChatDatasetV2::Setups,
        _ => dataset,
    }
}

/** Replaces model-produced comparison IDs with the two IDs established by the backend. */
fn bind_comparison_ids(
    query: &mut ChatStructuredQueryV2,
    comparison_ids: &[String],
) -> Result<(), WorkflowEnd> {
    let ChatStructuredQueryV2::Compare { ids, .. } = query else {
        return Err(WorkflowEnd::Error(AiEngineError::new(
            "invalid_query_plan",
            "Comparison execution requires a compare query.",
            true,
        )));
    };
    if comparison_ids.len() != 2 {
        return Err(WorkflowEnd::Error(AiEngineError::new(
            "invalid_comparison",
            "Comparison execution requires two known record IDs.",
            true,
        )));
    }
    *ids = comparison_ids.to_vec();

    Ok(())
}

/**
 * Selects the tool results that are safe and relevant for the user-visible answer.
 *
 * Routing receives every result so it can recover from semantic errors. The final
 * answer receives only successful results when recovery succeeded. If no call
 * succeeded, it receives only the latest failure so the model can explain the
 * unavailable data without narrating the complete retry history.
 */
fn tool_results_for_final_answer(tool_results: &[ChatToolResult]) -> Vec<ChatToolResult> {
    let has_successful_comparison = tool_results.iter().any(|tool_result| {
        tool_result.result.get("ok").and_then(Value::as_bool) == Some(true)
            && tool_result
                .result
                .pointer("/data/mode")
                .and_then(Value::as_str)
                == Some("compare")
    });
    let successful = tool_results
        .iter()
        .filter(|tool_result| {
            tool_result.result.get("ok").and_then(Value::as_bool) == Some(true)
                && (!has_successful_comparison
                    || tool_result
                        .result
                        .pointer("/data/mode")
                        .and_then(Value::as_str)
                        == Some("compare"))
        })
        .map(|tool_result| ChatToolResult {
            tool_name: tool_result.tool_name.clone(),
            arguments: json!({}),
            result: tool_result.result.clone(),
        })
        .collect::<Vec<_>>();

    if !successful.is_empty() {
        successful
    } else if tool_results.is_empty() {
        Vec::new()
    } else {
        vec![ChatToolResult {
            tool_name: "retrieval_status".into(),
            arguments: json!({}),
            result: json!({
                "ok": false,
                "data_available": false,
                "message": "The requested local data could not be retrieved."
            }),
        }]
    }
}

#[derive(Clone, Copy)]
enum RequestVisibility {
    Selection,
    Final { thinking_mode: bool },
}

/**
 * Sends a request to the local AI model and waits for the response.
 *
 * # Returns
 * The generated text from the AI model if successful, or an error if the request failed
 * or if it was cancelled.
 */
async fn run_model_request(
    ai_state: &LocalAiState,
    chat_state: &AiChatState,
    workflow_id: &str,
    cancellation: &CancellationToken,
    on_event: &Channel<AiChatEvent>,
    request: AiGenerationRequest,
    expected_model: &ModelProvenance,
    visibility: RequestVisibility,
) -> Result<String, WorkflowEnd> {
    ensure_not_cancelled(cancellation)?;
    let request_handle = ai_state.submit(request.bind(expected_model.clone(), None))?;
    let request_id = request_handle.request_id.clone();
    let mut events = request_handle.event_receiver;

    if !chat_state.set_runtime_request(workflow_id, Some(request_id.clone())) {
        let _ = ai_state.cancel_request(&request_id);
        return Err(WorkflowEnd::Cancelled);
    }

    if cancellation.is_cancelled() {
        let _ = ai_state.cancel_request(&request_id);
    }

    // macro for delivering events or cancelling the request if delivery fails
    macro_rules! deliver_or_cancel {
        ($delivery:expr) => {
            if let Err(error) = $delivery {
                let _ = ai_state.cancel_request(&request_id);
                chat_state.set_runtime_request(workflow_id, None);
                return Err(error);
            }
        };
    }

    let mut responding_emitted = false;
    while let Some(event) = events.recv().await {
        match event {
            AiGenerationEvent::Queued { .. } => deliver_or_cancel!(send_status(
                on_event,
                cancellation,
                workflow_id,
                AiChatWorkflowStatus::Queued,
            )),
            AiGenerationEvent::Loading { .. } => deliver_or_cancel!(send_status(
                on_event,
                cancellation,
                workflow_id,
                AiChatWorkflowStatus::Loading,
            )),
            AiGenerationEvent::Started { .. } => match visibility {
                RequestVisibility::Selection => deliver_or_cancel!(send_status(
                    on_event,
                    cancellation,
                    workflow_id,
                    AiChatWorkflowStatus::Routing,
                )),
                RequestVisibility::Final {
                    thinking_mode: true,
                } => deliver_or_cancel!(send_status(
                    on_event,
                    cancellation,
                    workflow_id,
                    AiChatWorkflowStatus::Thinking,
                )),
                RequestVisibility::Final {
                    thinking_mode: false,
                } => {
                    responding_emitted = true;
                    deliver_or_cancel!(send_status(
                        on_event,
                        cancellation,
                        workflow_id,
                        AiChatWorkflowStatus::Responding,
                    ));
                }
            },
            AiGenerationEvent::TextDelta { text, .. } => {
                if matches!(visibility, RequestVisibility::Final { .. }) {
                    if !responding_emitted {
                        responding_emitted = true;
                        deliver_or_cancel!(send_status(
                            on_event,
                            cancellation,
                            workflow_id,
                            AiChatWorkflowStatus::Responding,
                        ));
                    }
                    deliver_or_cancel!(send_event(
                        on_event,
                        cancellation,
                        AiChatEvent::TextDelta {
                            workflow_id: workflow_id.to_string(),
                            text,
                        },
                    ));
                }
            }
            AiGenerationEvent::Completed { result, .. } => {
                chat_state.set_runtime_request(workflow_id, None);
                ensure_not_cancelled(cancellation)?;
                return Ok(result.text);
            }
            AiGenerationEvent::Cancelled { .. } => {
                chat_state.set_runtime_request(workflow_id, None);
                return Err(WorkflowEnd::Cancelled);
            }
            AiGenerationEvent::Error { error, .. } => {
                chat_state.set_runtime_request(workflow_id, None);
                return Err(error.into());
            }
        }
    }

    // if the AI runtime stopped before completing the request, return an error
    chat_state.set_runtime_request(workflow_id, None);
    Err(WorkflowEnd::Error(AiEngineError::new(
        "engine_unavailable",
        "The local AI runtime stopped before completing the request.",
        true,
    )))
}

/**
 * Executes the specified chat tool with the given arguments.
 *
 * # Returns
 * Returns the result of the executed tool if successful, or an error if the execution failed.
 */
async fn execute_v2_tool(
    app_handle: Option<&AppHandle>,
    db_connection: &Arc<Mutex<Connection>>,
    selection: ChatRouterSelectionV2,
    planned_query: Option<(
        crate::local_ai::prompts::ChatDatasetV2,
        ChatStructuredQueryV2,
    )>,
    cancellation: &CancellationToken,
) -> Result<ChatToolResult, WorkflowEnd> {
    let connection = Arc::clone(db_connection);
    let token = cancellation.clone();
    let app = app_handle.cloned();
    let task = tauri::async_runtime::spawn_blocking(move || match selection {
        ChatRouterSelectionV2::Respond {} => Err(WorkflowEnd::Error(AiEngineError::new(
            "invalid_tool_action",
            "The chat workflow attempted to execute a response action as a tool.",
            false,
        ))),
        ChatRouterSelectionV2::QueryUserData { dataset, intent } => {
            let Some((planned_dataset, query)) = planned_query else {
                return Err(WorkflowEnd::Error(AiEngineError::new(
                    "missing_query_plan",
                    "The structured query plan is missing.",
                    true,
                )));
            };
            if planned_dataset != dataset {
                return Err(WorkflowEnd::Error(AiEngineError::new(
                    "invalid_query_plan",
                    "The structured query dataset changed unexpectedly.",
                    true,
                )));
            }
            let mut conn = connection.lock().map_err(|_| {
                WorkflowEnd::Error(AiEngineError::new(
                    "database_error",
                    "The local database is temporarily unavailable.",
                    true,
                ))
            })?;
            match ai_data::execute_structured_query(&mut conn, dataset, &query, &token) {
                Ok(data) => Ok(ChatToolResult {
                    tool_name: "query_user_data".to_string(),
                    arguments: json!({"dataset":dataset,"intent":intent}),
                    result: json!({"ok":true,"data":data}),
                }),
                Err(error) if !error.internal => Ok(ChatToolResult {
                    tool_name: "query_user_data".to_string(),
                    arguments: json!({"dataset":dataset,"intent":intent}),
                    result: json!({"ok":false,"error":{"code":error.code,"message":error.message}}),
                }),
                Err(error) => Err(WorkflowEnd::Error(AiEngineError::new(
                    error.code,
                    "The requested local data could not be retrieved.",
                    true,
                ))),
            }
        }
        ChatRouterSelectionV2::SummarizeLapTelemetry { lap_id } => {
            let Some(app) = app.as_ref() else {
                return Ok(ChatToolResult {
                    tool_name: "summarize_lap_telemetry".to_string(),
                    arguments: json!({}),
                    result: json!({"ok":false,"error":{"code":"telemetry_unavailable","message":"Telemetry access is unavailable."}}),
                });
            };
            let conn = connection.lock().map_err(|_| {
                WorkflowEnd::Error(AiEngineError::new(
                    "database_error",
                    "The local database is temporarily unavailable.",
                    true,
                ))
            })?;
            telemetry_tool_result(
                "summarize_lap_telemetry",
                ai_telemetry::summarize_lap(app, &conn, &lap_id, &token),
            )
        }
        ChatRouterSelectionV2::SummarizeSessionTelemetry { session_id } => {
            let Some(app) = app.as_ref() else {
                return Ok(ChatToolResult {
                    tool_name: "summarize_session_telemetry".to_string(),
                    arguments: json!({}),
                    result: json!({"ok":false,"error":{"code":"telemetry_unavailable","message":"Telemetry access is unavailable."}}),
                });
            };
            let conn = connection.lock().map_err(|_| {
                WorkflowEnd::Error(AiEngineError::new(
                    "database_error",
                    "The local database is temporarily unavailable.",
                    true,
                ))
            })?;
            telemetry_tool_result(
                "summarize_session_telemetry",
                ai_telemetry::summarize_session(app, &conn, &session_id, &token),
            )
        }
        ChatRouterSelectionV2::CompareLapTelemetry { lap_ids } => {
            let Some(app) = app.as_ref() else {
                return Ok(ChatToolResult {
                    tool_name: "compare_lap_telemetry".to_string(),
                    arguments: json!({}),
                    result: json!({"ok":false,"error":{"code":"telemetry_unavailable","message":"Telemetry access is unavailable."}}),
                });
            };
            let conn = connection.lock().map_err(|_| {
                WorkflowEnd::Error(AiEngineError::new(
                    "database_error",
                    "The local database is temporarily unavailable.",
                    true,
                ))
            })?;
            telemetry_tool_result(
                "compare_lap_telemetry",
                ai_telemetry::compare_laps(app, &conn, &lap_ids, &token),
            )
        }
    });
    let mut result = task.await.map_err(|_| {
        WorkflowEnd::Error(AiEngineError::new(
            "tool_failed",
            "The local data task stopped unexpectedly.",
            true,
        ))
    })??;
    bound_tool_result(&mut result)?;

    Ok(result)
}

/** Creates a `ChatToolResult` object from the telemetry result. */
fn telemetry_tool_result(
    name: &str,
    result: Result<Value, ai_telemetry::AiTelemetryError>,
) -> Result<ChatToolResult, WorkflowEnd> {
    match result {
        Ok(data) => Ok(ChatToolResult {
            tool_name: name.to_string(),
            arguments: json!({}),
            result: json!({"ok":true,"data":data}),
        }),
        Err(error) if !error.internal => Ok(ChatToolResult {
            tool_name: name.to_string(),
            arguments: json!({}),
            result: json!({"ok":false,"error":{"code":error.code,"message":error.message}}),
        }),
        Err(error) => Err(WorkflowEnd::Error(AiEngineError::new(
            error.code,
            "The requested telemetry could not be retrieved.",
            true,
        ))),
    }
}

/**
 * Ensures that the size of the `ChatToolResult` does not exceed the maximum allowed characters.
 *
 * If the result is too large, it attempts to trim telemetry regions or pop data arrays to reduce the size.
 * Returns an error if the result cannot be bounded within the allowed size.
 */
fn bound_tool_result(result: &mut ChatToolResult) -> Result<(), WorkflowEnd> {
    loop {
        let size = serde_json::to_string(result)
            .map_err(|_| {
                WorkflowEnd::Error(AiEngineError::new(
                    "serialization_failed",
                    "The local tool result could not be prepared.",
                    true,
                ))
            })?
            .chars()
            .count();
        if size <= MAX_TOOL_RESULT_CHARS {
            return Ok(());
        }

        if result.tool_name.contains("telemetry") && trim_one_telemetry_region(result) {
            continue;
        }

        if result.tool_name == "query_user_data" {
            if let Some(len) = pop_data_array(result, "rows") {
                if let Some(meta) = result.result.pointer_mut("/data/meta") {
                    let offset = meta.get("offset").and_then(Value::as_u64).unwrap_or(0);
                    meta["truncated"] = json!(true);
                    meta["returned"] = json!(len);
                    meta["next_offset"] = json!(offset + len as u64);
                }
                continue;
            }
            if let Some(len) = pop_data_array(result, "groups") {
                if let Some(meta) = result.result.pointer_mut("/data/meta") {
                    meta["truncated"] = json!(true);
                    meta["returned"] = json!(len);
                }
                continue;
            }
            if trim_one_query_comparison_item(result) {
                continue;
            }
            if trim_one_query_comparison_delta(result) {
                continue;
            }
        } else if result.tool_name == "summarize_session_telemetry" {
            if let Some(len) = pop_data_array(result, "laps") {
                if let Some(data) = result.result.get_mut("data") {
                    data["truncated"] = json!(true);
                    data["returned_lap_count"] = json!(len);
                }
                continue;
            }
        }

        result.result = json!({
            "ok":false,
            "error":{
                "code":"result_too_large",
                "message":"The requested result was too large. Narrow the query."
            }
        });
    }
}

/** Applies the production result-size policy to frozen thesis fixture data. */
#[cfg(feature = "thesis-eval")]
pub(crate) fn bound_evaluation_tool_result(
    result: &mut ChatToolResult,
) -> Result<(), AiEngineError> {
    bound_tool_result(result).map_err(|error| match error {
        WorkflowEnd::Cancelled => {
            AiEngineError::new("cancelled", "The local AI request was cancelled.", true)
        }
        WorkflowEnd::Error(error) => error,
    })
}

/** Applies the production chat-history validation policy to thesis cases. */
#[cfg(feature = "thesis-eval")]
pub(crate) fn validate_evaluation_chat_history(
    turns: Vec<ChatTurnV1>,
) -> Result<Vec<ChatTurnV1>, AiEngineError> {
    validate_chat_history(turns)
}

/**
 * Trims one child item from a multi-row structured comparison while preserving
 * both parent records and the original item totals in metadata.
 *
 * # Returns
 * `true` if an item was trimmed, `false` otherwise.
 */
fn trim_one_query_comparison_item(result: &mut ChatToolResult) -> bool {
    let Some(data) = result.result.get_mut("data") else {
        return false;
    };
    if data.get("mode").and_then(Value::as_str) != Some("compare") {
        return false;
    }

    let returned_counts = {
        let Some(records) = data.get_mut("records").and_then(Value::as_array_mut) else {
            return false;
        };
        if records.len() != 2 {
            return false;
        }

        let Some(index) = records
            .iter()
            .enumerate()
            .filter_map(|(index, record)| {
                let len = record.get("items")?.as_array()?.len();
                (len > 1).then_some((index, len))
            })
            .max_by_key(|(_, len)| *len)
            .map(|(index, _)| index)
        else {
            return false;
        };
        records[index]
            .get_mut("items")
            .and_then(Value::as_array_mut)
            .expect("comparison item array was validated")
            .pop();

        [
            records[0]
                .get("items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
            records[1]
                .get("items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
        ]
    };

    if let Some(meta) = data.get_mut("meta") {
        meta["truncated"] = json!(true);
        meta["returned_first_item_count"] = json!(returned_counts[0]);
        meta["returned_second_item_count"] = json!(returned_counts[1]);
    }

    true
}

/**
 * Trims one backend-calculated delta from an oversized structured comparison.
 *
 * # Returns
 * `true` if a delta was trimmed, `false` otherwise.
 */
fn trim_one_query_comparison_delta(result: &mut ChatToolResult) -> bool {
    let Some(data) = result.result.get_mut("data") else {
        return false;
    };
    if data.get("mode").and_then(Value::as_str) != Some("compare") {
        return false;
    }

    let (original_count, returned_count) = {
        let Some(deltas) = data
            .get_mut("delta_second_minus_first")
            .and_then(Value::as_array_mut)
        else {
            return false;
        };
        if deltas.len() <= 1 {
            return false;
        }

        let original_count = deltas.len();
        deltas.pop();
        (original_count, deltas.len())
    };

    if let Some(meta) = data.get_mut("meta") {
        meta["truncated"] = json!(true);
        if meta.get("total_delta_count").is_none() {
            meta["total_delta_count"] = json!(original_count);
        }
        meta["returned_delta_count"] = json!(returned_count);
    }

    true
}

/**
 * Pops an element from the specified data array within the `ChatToolResult`.
 *
 * # Arguments
 * * `result` - The chat tool result containing the data array.
 * * `key` - The key of the data array to pop from.
 *
 * # Returns
 * The new length of the array if an element was successfully popped,
 * or `None` if the array is too small or does not exist.
 */
fn pop_data_array(result: &mut ChatToolResult, key: &str) -> Option<usize> {
    let array = result
        .result
        .get_mut("data")?
        .get_mut(key)?
        .as_array_mut()?;
    if array.len() <= 1 {
        return None;
    }
    array.pop()?;

    Some(array.len())
}

/**
 * Trims one telemetry region from the `ChatToolResult`, either from the top-level "regions" array
 * or from the "regions" array within each lap.
 *
 * # Returns
 * `true` if a telemetry region was trimmed, `false` otherwise.
 */
fn trim_one_telemetry_region(result: &mut ChatToolResult) -> bool {
    let Some(data) = result.result.get_mut("data") else {
        return false;
    };
    let mut trimmed = data
        .get_mut("regions")
        .and_then(Value::as_array_mut)
        .is_some_and(|regions| regions.pop().is_some());
    if !trimmed {
        trimmed = data
            .get_mut("laps")
            .and_then(Value::as_array_mut)
            .is_some_and(|laps| {
                laps.iter_mut().rev().any(|lap| {
                    lap.get_mut("regions")
                        .and_then(Value::as_array_mut)
                        .is_some_and(|regions| regions.pop().is_some())
                })
            });
    }
    if !trimmed {
        trimmed = data
            .pointer_mut("/delta_second_minus_first/regions/items")
            .and_then(Value::as_array_mut)
            .is_some_and(|regions| regions.pop().is_some());
        if trimmed {
            let returned = data
                .pointer("/delta_second_minus_first/regions/items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if let Some(regions) = data.pointer_mut("/delta_second_minus_first/regions") {
                regions["truncated"] = json!(true);
                regions["returned_region_count"] = json!(returned);
            }
        }
    }
    if trimmed {
        let count = data
            .get("truncated_region_count")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        data["truncated"] = json!(true);
        data["truncated_region_count"] = json!(count);
    }

    trimmed
}

/**
 * Validates the chat history to ensure it alternates between user and assistant messages,
 * starts with a user message, and that user messages do not exceed the maximum allowed length.
 *
 * # Returns
 * The normalized chat history if it is valid, or an error otherwise.
 */
fn validate_chat_history(turns: Vec<ChatTurnV1>) -> Result<Vec<ChatTurnV1>, AiEngineError> {
    if turns.is_empty() {
        return Err(invalid_history("Chat history must contain a user message."));
    }

    let mut normalized = Vec::with_capacity(turns.len());
    for (index, mut turn) in turns.into_iter().enumerate() {
        turn.content = turn.content.trim().to_string();
        if turn.content.is_empty() {
            return Err(invalid_history("Chat messages cannot be empty."));
        }

        let expected_role = if index % 2 == 0 {
            ChatTurnRoleV1::User
        } else {
            ChatTurnRoleV1::Assistant
        };
        if turn.role != expected_role {
            return Err(invalid_history(
                "Chat history must alternate user and assistant messages, starting with the user.",
            ));
        }

        if turn.role == ChatTurnRoleV1::User
            && turn.content.chars().count() > MAX_USER_MESSAGE_CHARS
        {
            return Err(invalid_history(
                "User messages may contain at most 4000 characters.",
            ));
        }
        normalized.push(turn);
    }

    if normalized.last().map(|turn| turn.role) != Some(ChatTurnRoleV1::User) {
        return Err(invalid_history(
            "Chat history must end with the current user message.",
        ));
    }

    Ok(trim_history(&normalized, MAX_PROMPT_DATA_CHARS))
}

/**
 * Returns the chat turns and tool results that fit within the specified character budget.
 */
fn prompt_context_within_budget(
    turns: &[ChatTurnV1],
    tool_results: &[ChatToolResult],
    current_time_utc: &str,
) -> (Vec<ChatTurnV1>, Vec<ChatToolResult>) {
    let latest = turns
        .last()
        .cloned()
        .expect("validated chat history always has a final user turn");
    let mut retained_turns = vec![latest];
    let mut retained_results = Vec::new();
    for result in tool_results.iter().rev() {
        retained_results.insert(0, result.clone());
        if prompt_data_chars(current_time_utc, &retained_turns, &retained_results)
            > MAX_PROMPT_DATA_CHARS
        {
            retained_results.remove(0);
        }
    }

    for pair in turns[..turns.len() - 1].rchunks_exact(2) {
        retained_turns.insert(0, pair[1].clone());
        retained_turns.insert(0, pair[0].clone());
        if prompt_data_chars(current_time_utc, &retained_turns, &retained_results)
            > MAX_PROMPT_DATA_CHARS
        {
            // remove the last assistant-user pair
            retained_turns.remove(0);
            retained_turns.remove(0);
            break;
        }
    }

    (retained_turns, retained_results)
}

/**
 * Returns the number of characters in the prompt data, including the current time,
 * chat turns, and tool results.
 */
fn prompt_data_chars(
    current_time_utc: &str,
    turns: &[ChatTurnV1],
    tool_results: &[ChatToolResult],
) -> usize {
    #[derive(Serialize)]
    struct PromptData<'a> {
        current_time_utc: &'a str,
        turns: &'a [ChatTurnV1],
        tool_results: &'a [ChatToolResult],
    }

    serde_json::to_string(&PromptData {
        current_time_utc,
        turns,
        tool_results,
    })
    .map(|value| value.chars().count())
    .unwrap_or(usize::MAX)
}

/**
 * Trims the chat history to fit within the specified character budget.
 *
 * # Returns
 * A vector containing the trimmed chat history that fits within the
 * specified character budget.
 */
fn trim_history(turns: &[ChatTurnV1], budget: usize) -> Vec<ChatTurnV1> {
    let latest = turns
        .last()
        .cloned()
        .expect("validated chat history always contains a user turn");
    let mut retained_turns = vec![latest.clone()];
    let mut used = serde_json::to_string(&latest)
        .map(|value| value.chars().count())
        .unwrap_or(budget);
    let complete_history = &turns[..turns.len() - 1];

    for pair in complete_history.rchunks_exact(2) {
        let pair_size = pair
            .iter()
            .map(|turn| {
                serde_json::to_string(turn)
                    .map(|value| value.chars().count())
                    .unwrap_or(budget)
            })
            .sum::<usize>();

        // if the pair would exceed the budget, stop adding more turns
        if used + pair_size > budget {
            break;
        }

        retained_turns.insert(0, pair[1].clone());
        retained_turns.insert(0, pair[0].clone());
        used += pair_size;
    }

    retained_turns
}

/** Creates an `AiEngineError` indicating invalid chat history. */
fn invalid_history(message: &str) -> AiEngineError {
    AiEngineError::new("invalid_history", message, false)
}

/** Ensures that the workflow has not been cancelled. Returns an error if it has. */
fn ensure_not_cancelled(cancellation: &CancellationToken) -> Result<(), WorkflowEnd> {
    if cancellation.is_cancelled() {
        Err(WorkflowEnd::Cancelled)
    } else {
        Ok(())
    }
}

/** Sends a status update for the AI chat workflow through the provided channel. */
fn send_status(
    on_event: &Channel<AiChatEvent>,
    cancellation: &CancellationToken,
    workflow_id: &str,
    status: AiChatWorkflowStatus,
) -> Result<(), WorkflowEnd> {
    send_event(
        on_event,
        cancellation,
        AiChatEvent::Status {
            workflow_id: workflow_id.to_string(),
            status,
        },
    )
}

/** Sends an AI chat event through the provided channel. */
fn send_event(
    on_event: &Channel<AiChatEvent>,
    cancellation: &CancellationToken,
    event: AiChatEvent,
) -> Result<(), WorkflowEnd> {
    ensure_not_cancelled(cancellation)?;
    on_event.send(event).map_err(|_| {
        cancellation.cancel();
        WorkflowEnd::Cancelled
    })
}

#[cfg(test)]
mod v2_tests {
    use super::*;
    use crate::local_ai::tests::{chat_test_runtime, MockAction};
    use crate::query::test_support::database_with_connection;
    use tauri::ipc::InvokeResponseBody;

    /** Creates a `ChatTurnV1` representing a user message with the given content. */
    fn user(content: &str) -> ChatTurnV1 {
        ChatTurnV1 {
            role: ChatTurnRoleV1::User,
            content: content.into(),
        }
    }

    /** Returns a channel that accepts every workflow event. */
    fn accepting_channel() -> Channel<AiChatEvent> {
        Channel::new(|_| Ok(()))
    }

    #[test]
    fn history_validation_and_result_bounding_remain_enforced() {
        assert_eq!(
            validate_chat_history(vec![user(" hello ")]).unwrap()[0].content,
            "hello"
        );
        assert!(validate_chat_history(Vec::new()).is_err());

        let mut result = ChatToolResult {
            tool_name: "query_user_data".into(),
            arguments: json!({}),
            result: json!({"ok":true,"data":{"rows":[{"value":"x".repeat(MAX_TOOL_RESULT_CHARS)}],"meta":{"truncated":false,"returned":1}}}),
        };
        bound_tool_result(&mut result).unwrap();
        assert!(serde_json::to_string(&result).unwrap().len() <= MAX_TOOL_RESULT_CHARS);

        let mut paged = ChatToolResult {
            tool_name: "query_user_data".into(),
            arguments: json!({"dataset":"laps"}),
            result: json!({"ok":true,"data":{
                "rows":[{"value":"x".repeat(7000)},{"value":"y".repeat(7000)}],
                "meta":{"total_matches":10,"returned":2,"offset":4,"truncated":true,"next_offset":6}
            }}),
        };
        bound_tool_result(&mut paged).unwrap();
        assert_eq!(paged.result["data"]["meta"]["returned"], 1);
        assert_eq!(paged.result["data"]["meta"]["next_offset"], 5);

        let mut comparison = ChatToolResult {
            tool_name: "compare_lap_telemetry".into(),
            arguments: json!({}),
            result: json!({"ok":true,"data":{"laps":[
                {"lap_id":"a","regions":[{"name":"x".repeat(7000)}]},
                {"lap_id":"b","regions":[{"name":"y".repeat(7000)}]}
            ],"delta_second_minus_first":{"regions":{"items":[
                {"name":"z".repeat(13000)}
            ]}}}}),
        };
        bound_tool_result(&mut comparison).unwrap();
        assert_eq!(
            comparison.result["data"]["laps"].as_array().unwrap().len(),
            2
        );
        assert_eq!(comparison.result["data"]["truncated"], true);
        assert_eq!(
            comparison.result["data"]["delta_second_minus_first"]["regions"]
                ["returned_region_count"],
            0
        );

        let mut multirow_comparison = ChatToolResult {
            tool_name: "query_user_data".into(),
            arguments: json!({"dataset":"setup_values"}),
            result: json!({"ok":true,"data":{
                "dataset":"setup_values",
                "mode":"compare",
                "records":[
                    {"setup_id":"a","items":[{"key":"one","value":"x".repeat(4000)},{"key":"two","value":"x".repeat(4000)}]},
                    {"setup_id":"b","items":[{"key":"one","value":"y".repeat(4000)},{"key":"two","value":"y".repeat(4000)}]}
                ],
                "delta_second_minus_first":[
                    {"key":{"key":"one"},"values":{"value":1.0}},
                    {"key":{"key":"two"},"values":{"value":2.0}}
                ],
                "meta":{"returned":2,"first_item_count":2,"second_item_count":2,"truncated":false}
            }}),
        };
        bound_tool_result(&mut multirow_comparison).unwrap();
        assert_eq!(multirow_comparison.result["ok"], true);
        assert_eq!(
            multirow_comparison.result["data"]["records"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            multirow_comparison.result["data"]["meta"]["truncated"],
            true
        );
        assert_eq!(
            multirow_comparison.result["data"]["meta"]["returned_first_item_count"],
            1
        );
        assert_eq!(
            multirow_comparison.result["data"]["meta"]["returned_second_item_count"],
            1
        );
        assert!(
            serde_json::to_string(&multirow_comparison)
                .unwrap()
                .chars()
                .count()
                <= MAX_TOOL_RESULT_CHARS
        );
    }

    #[test]
    fn workflow_state_still_allows_only_one_active_request() {
        let state = AiChatState::default();
        let (id, _) = state.start().unwrap();
        assert_eq!(state.start().unwrap_err().code, "chat_busy");
        assert_eq!(state.finish(&id), Some(false));
    }

    #[test]
    fn evaluation_collection_has_fifty_bounded_cases() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("ai_chat_eval_cases.json")).unwrap();
        assert_eq!(cases.len(), 50);
        assert!(cases.iter().all(|case| case["question"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
            && case["action"].as_str().is_some()));
    }

    #[tokio::test]
    async fn workflow_routes_plans_executes_and_grounds_with_v2_contracts() {
        let (runtime,control)=chat_test_runtime([
            MockAction::Succeed(vec![r#"{"action":"query_user_data","dataset":"sessions","intent":"rows"}"#.into()]),
            MockAction::Succeed(vec![r#"{"mode":"rows","fields":["session_id","best_lap_time_ms"],"filters":[],"date_range":null,"sort":[],"limit":20,"offset":0}"#.into()]),
            MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
            MockAction::Succeed(vec!["Your best lap was 1:30.000.".into()]),
        ]);
        let connection = database_with_connection();
        connection.execute_batch("CREATE TABLE tracks(id TEXT PRIMARY KEY,name TEXT,abbreviation TEXT,is_clockwise INTEGER);CREATE TABLE track_layouts(id TEXT PRIMARY KEY,track_id TEXT,name TEXT,length INTEGER,turns INTEGER);INSERT INTO tracks VALUES('track','Spa','SPA',1);INSERT INTO track_layouts VALUES('layout','track','GP',7004,20);INSERT INTO sessions(id,game_id,layout_id,car_id,status,length,session_type,is_online,started_at,ended_at,conditions,average_temperature,analysis_status,analysis_metrics,analysis_feedback,is_synced,sync_excluded,needs_setup_link_refresh)VALUES('s','game-1','layout','car-1','finished',1000,'practice',0,'2026-01-01T10:00:00Z','2026-01-01T11:00:00Z','dry',20,'completed','[]','[]',0,0,0);INSERT INTO laps VALUES('l','s',1,90000,30000,30000,30000,1,NULL,'dry','clear',20,30,'optimal',1,0,'north');").unwrap();
        let connection = Arc::new(Mutex::new(connection));
        let state = AiChatState::default();
        let (id, cancellation) = state.start().unwrap();
        let channel = Channel::new(|body| {
            match body {
                InvokeResponseBody::Json(_) | InvokeResponseBody::Raw(_) => {}
            }
            Ok(())
        });
        let result = run_chat_workflow(
            None,
            &runtime,
            &state,
            &connection,
            &id,
            cancellation,
            vec![user("What was my best lap?")],
            false,
            &channel,
        )
        .await
        .unwrap();
        assert_eq!(result, ("Your best lap was 1:30.000.".into(), true));
        let requests = control.requests();
        assert_eq!(
            requests
                .iter()
                .map(|r| r.contract_version)
                .collect::<Vec<_>>(),
            vec![
                "chat_tool_router.v2",
                "chat_query_planner.v2",
                "chat_tool_router.v2",
                "chat_grounded.v2"
            ]
        );
        assert!(requests[0].structured && requests[1].structured);
        assert!(!requests[2].thinking && !requests[3].thinking);
        assert!(requests
            .iter()
            .all(|request| request.maximum_output_tokens > 0));
        assert!(requests[3]
            .messages
            .iter()
            .any(|message| message.contains("90000")));
    }

    #[tokio::test]
    async fn workflow_discovers_two_records_then_executes_the_routed_comparison() {
        const OLDER_SESSION_ID: &str = "11111111-1111-4111-8111-111111111111";
        const NEWER_SESSION_ID: &str = "22222222-2222-4222-8222-222222222222";
        let (runtime, control) = chat_test_runtime([
            MockAction::Succeed(vec![r#"{"action":"query_user_data","dataset":"sessions","intent":"compare"}"#.into()]),
            MockAction::Succeed(vec![r#"{"mode":"rows","fields":["ended_at"],"filters":[],"date_range":null,"sort":[{"field":"ended_at","direction":"desc"}],"limit":20,"offset":7}"#.into()]),
            MockAction::Succeed(vec![r#"{"mode":"compare","ids":["model-id-one","model-id-two"],"fields":["best_lap_time_ms","total_lap_count"]}"#.into()]),
            MockAction::Succeed(vec!["The newer session was five seconds faster.".into()]),
        ]);
        let connection = database_with_connection();
        connection
            .execute_batch(&format!(
                r#"CREATE TABLE tracks(id TEXT PRIMARY KEY,name TEXT,abbreviation TEXT,is_clockwise INTEGER);
                   CREATE TABLE track_layouts(id TEXT PRIMARY KEY,track_id TEXT,name TEXT,length INTEGER,turns INTEGER);
                   INSERT INTO tracks VALUES('track','Spa','SPA',1);
                   INSERT INTO track_layouts VALUES('layout','track','GP',7004,20);
                   INSERT INTO sessions(id,game_id,layout_id,car_id,status,length,session_type,is_online,started_at,ended_at,conditions,average_temperature,analysis_status,analysis_metrics,analysis_feedback,is_synced,sync_excluded,needs_setup_link_refresh)
                   VALUES('{OLDER_SESSION_ID}','game-1','layout','car-1','finished',1000,'practice',0,'2026-01-01T10:00:00Z','2026-01-01T11:00:00Z','dry',20,'completed','[]','[]',0,0,0);
                   INSERT INTO sessions(id,game_id,layout_id,car_id,status,length,session_type,is_online,started_at,ended_at,conditions,average_temperature,analysis_status,analysis_metrics,analysis_feedback,is_synced,sync_excluded,needs_setup_link_refresh)
                   VALUES('{NEWER_SESSION_ID}','game-1','layout','car-1','finished',1000,'practice',0,'2026-02-01T10:00:00Z','2026-02-01T11:00:00Z','dry',20,'completed','[]','[]',0,0,0);
                   INSERT INTO laps VALUES('lap-old','{OLDER_SESSION_ID}',1,95000,31000,32000,32000,1,NULL,'dry','clear',20,30,'optimal',1,0,'north');
                   INSERT INTO laps VALUES('lap-new','{NEWER_SESSION_ID}',1,90000,30000,30000,30000,1,NULL,'dry','clear',20,30,'optimal',1,0,'north');"#
            ))
            .unwrap();
        let connection = Arc::new(Mutex::new(connection));
        let state = AiChatState::default();
        let (id, cancellation) = state.start().unwrap();

        let result = run_chat_workflow(
            None,
            &runtime,
            &state,
            &connection,
            &id,
            cancellation,
            vec![user("Compare my latest two sessions")],
            false,
            &accepting_channel(),
        )
        .await
        .unwrap();

        assert_eq!(
            result,
            ("The newer session was five seconds faster.".into(), true)
        );
        let requests = control.requests();
        assert_eq!(
            requests
                .iter()
                .map(|request| request.contract_version)
                .collect::<Vec<_>>(),
            vec![
                "chat_tool_router.v2",
                "chat_query_planner.v2",
                "chat_query_planner.v2",
                "chat_grounded.v2",
            ]
        );
        assert!(requests[1]
            .messages
            .iter()
            .any(|message| message.contains("\"intent\":\"rows\"")));
        assert!(requests[2]
            .messages
            .iter()
            .any(|message| message.contains(NEWER_SESSION_ID)
                && message.contains(OLDER_SESSION_ID)
                && message.contains("\"intent\":\"compare\"")));
        let final_prompt = requests[3].messages.join("\n");
        assert!(final_prompt.contains("\"mode\":\"compare\""));
        assert!(final_prompt.contains("\"best_lap_time_ms\":5000.0"));
        assert!(!final_prompt.contains("\"mode\":\"rows\""));
        assert!(!final_prompt.contains("model-id-one"));
    }

    #[tokio::test]
    async fn workflow_executes_at_most_three_tools_before_grounding() {
        let router =
            r#"{"action":"query_user_data","dataset":"games","intent":"rows"}"#.to_string();
        let planner = r#"{"mode":"rows","fields":["game_id"],"filters":[],"date_range":null,"sort":[],"limit":1,"offset":0}"#.to_string();
        let (runtime, control) = chat_test_runtime([
            MockAction::Succeed(vec![router.clone()]),
            MockAction::Succeed(vec![planner.clone()]),
            MockAction::Succeed(vec![router.clone()]),
            MockAction::Succeed(vec![planner.clone()]),
            MockAction::Succeed(vec![router]),
            MockAction::Succeed(vec![planner]),
            MockAction::Succeed(vec!["Three bounded lookups completed.".into()]),
        ]);
        let connection = Arc::new(Mutex::new(database_with_connection()));
        let state = AiChatState::default();
        let (id, cancellation) = state.start().unwrap();
        let result = run_chat_workflow(
            None,
            &runtime,
            &state,
            &connection,
            &id,
            cancellation,
            vec![user("Keep looking up games")],
            false,
            &accepting_channel(),
        )
        .await
        .unwrap();

        assert_eq!(result, ("Three bounded lookups completed.".into(), true));
        let requests = control.requests();
        assert_eq!(requests.len(), 7);
        assert_eq!(
            requests
                .iter()
                .filter(|request| request.contract_version == "chat_tool_router.v2")
                .count(),
            MAX_TOOL_SELECTION_ITERATIONS
        );
        assert_eq!(
            requests
                .iter()
                .filter(|request| request.contract_version == "chat_query_planner.v2")
                .count(),
            MAX_TOOL_SELECTION_ITERATIONS
        );
        assert_eq!(
            requests.last().unwrap().contract_version,
            "chat_grounded.v2"
        );
        assert_eq!(state.finish(&id), Some(false));
    }

    #[tokio::test]
    async fn workflow_exposes_semantic_query_errors_to_router_then_grounds_on_retry() {
        let (runtime, control) = chat_test_runtime([
            MockAction::Succeed(vec![
                r#"{"action":"query_user_data","dataset":"games","intent":"rows"}"#.into(),
            ]),
            MockAction::Succeed(vec![r#"{"mode":"rows","fields":["source_path"],"filters":[],"date_range":null,"sort":[],"limit":1,"offset":0}"#.into()]),
            MockAction::Succeed(vec![
                r#"{"action":"query_user_data","dataset":"games","intent":"rows"}"#.into(),
            ]),
            MockAction::Succeed(vec![r#"{"mode":"rows","fields":["game_id","name"],"filters":[],"date_range":null,"sort":[],"limit":1,"offset":0}"#.into()]),
            MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
            MockAction::Succeed(vec!["The game lookup succeeded.".into()]),
        ]);
        let connection = Arc::new(Mutex::new(database_with_connection()));
        let state = AiChatState::default();
        let (id, cancellation) = state.start().unwrap();
        let result = run_chat_workflow(
            None,
            &runtime,
            &state,
            &connection,
            &id,
            cancellation,
            vec![user("Which game is available?")],
            false,
            &accepting_channel(),
        )
        .await
        .unwrap();

        assert_eq!(result, ("The game lookup succeeded.".into(), true));
        let requests = control.requests();
        assert!(requests[2]
            .messages
            .iter()
            .any(|message| message.contains("invalid_field")));
        assert!(!requests[5]
            .messages
            .iter()
            .any(|message| message.contains("invalid_field")));
        assert!(requests[5]
            .messages
            .iter()
            .any(|message| message.contains("game_id")));
        assert_eq!(state.finish(&id), Some(false));
    }
}

/** Legacy version 1 tests, kept for reference. */
#[cfg(all(test, any()))]
mod v1_tests {
    use super::*;
    use crate::local_ai::tests::{chat_test_runtime, MockAction, MockRequestSnapshot};
    use crate::query::test_support::database_with_connection;
    use tauri::ipc::InvokeResponseBody;

    /** Returns a connection to the workflow database with pre-populated test data. */
    fn workflow_connection() -> Arc<Mutex<Connection>> {
        let connection = database_with_connection();
        connection
            .execute_batch(
                r#"CREATE TABLE tracks (
                       id TEXT PRIMARY KEY, name TEXT, abbreviation TEXT, is_clockwise INTEGER
                   );
                   CREATE TABLE track_layouts (
                       id TEXT PRIMARY KEY, track_id TEXT, name TEXT, length INTEGER, turns INTEGER
                   );
                   INSERT INTO tracks VALUES ('track-1', 'Spa', 'SPA', 1);
                   INSERT INTO track_layouts VALUES ('layout-1', 'track-1', 'GP', 7004, 20);
                   INSERT INTO sessions (
                       id, game_id, layout_id, car_id, status, session_type, started_at, ended_at,
                       conditions, analysis_status, analysis_metrics, analysis_feedback,
                       is_synced, sync_excluded, needs_setup_link_refresh
                   ) VALUES (
                       'session-1', 'game-1', 'layout-1', 'car-1', 'completed', 'practice',
                       '2026-01-01T10:00:00Z', '2026-01-01T11:00:00Z', 'dry', 'completed',
                       '[]', '[]', 0, 0, 0
                   );
                   INSERT INTO laps VALUES
                       ('lap-1', 'session-1', 1, 90000, 30000, 30000, 30000, 1, NULL,
                        'dry', 'clear', 20, 30, 'optimal', 1, 0, 'north'),
                       ('lap-2', 'session-1', 2, 91000, 30000, 30500, 30500, 1, NULL,
                        'dry', 'clear', 20, 30, 'optimal', 1, 0, 'north');"#,
            )
            .unwrap();

        Arc::new(Mutex::new(connection))
    }

    /** Returns a recording channel and a shared vector of captured events. */
    fn recording_channel<F>(hook: F) -> (Channel<AiChatEvent>, Arc<Mutex<Vec<Value>>>)
    where
        F: Fn(&Value) -> tauri::Result<()> + Send + Sync + 'static,
    {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured_events = Arc::clone(&events);
        let channel = Channel::new(move |body| {
            let json = match body {
                InvokeResponseBody::Json(json) => json,
                InvokeResponseBody::Raw(bytes) => String::from_utf8(bytes)
                    .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?,
            };
            let event: Value = serde_json::from_str(&json)?;
            hook(&event)?;
            captured_events
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(event);
            Ok(())
        });

        (channel, events)
    }

    /** Returns a snapshot of the captured events. */
    fn events_snapshot(events: &Arc<Mutex<Vec<Value>>>) -> Vec<Value> {
        events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /**
     * Returns the position of the first event matching the given type and optional status.
     * Panics if not found.
     */
    fn event_position(events: &[Value], event_type: &str, status: Option<&str>) -> usize {
        events
            .iter()
            .position(|event| {
                event["type"] == event_type
                    && status.is_none_or(|expected| event["status"] == expected)
            })
            .unwrap_or_else(|| panic!("missing {event_type} event with status {status:?}"))
    }

    /** Returns a vector of statuses from the captured events. */
    fn statuses(events: &[Value]) -> Vec<&str> {
        events
            .iter()
            .filter(|event| event["type"] == "status")
            .map(|event| event["status"].as_str().unwrap())
            .collect()
    }

    /** Asserts that the given result represents a cancelled workflow. */
    fn assert_cancelled(result: Result<(String, bool), WorkflowEnd>) {
        assert!(matches!(result, Err(WorkflowEnd::Cancelled)));
    }

    /**
     * Runs a successful workflow with the given actions and thinking mode, returning the result,
     * captured events and request snapshots.
     */
    async fn successful_workflow(
        actions: Vec<MockAction>,
        thinking_mode: bool,
    ) -> ((String, bool), Vec<Value>, Vec<MockRequestSnapshot>) {
        successful_workflow_for_turns(actions, thinking_mode, vec![user("How am I doing?")]).await
    }

    /** Runs a successful workflow with explicit conversation turns. */
    async fn successful_workflow_for_turns(
        actions: Vec<MockAction>,
        thinking_mode: bool,
        turns: Vec<ChatTurnV1>,
    ) -> ((String, bool), Vec<Value>, Vec<MockRequestSnapshot>) {
        let (runtime, control) = chat_test_runtime(actions);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let (channel, events) = recording_channel(|_| Ok(()));
        let result = run_chat_workflow(
            &runtime,
            &chat_state,
            &workflow_connection(),
            &workflow_id,
            cancellation,
            turns,
            thinking_mode,
            &channel,
        )
        .await;
        assert_eq!(chat_state.finish(&workflow_id), Some(false));
        let result = match result {
            Ok(result) => result,
            Err(WorkflowEnd::Cancelled) => panic!("workflow was unexpectedly cancelled"),
            Err(WorkflowEnd::Error(error)) => panic!("workflow failed: {}", error.message),
        };

        (result, events_snapshot(&events), control.requests())
    }

    /** Returns a user chat turn with the given content. */
    fn user(content: impl Into<String>) -> ChatTurnV1 {
        ChatTurnV1 {
            role: ChatTurnRoleV1::User,
            content: content.into(),
        }
    }

    /** Returns an assistant chat turn with the given content. */
    fn assistant(content: impl Into<String>) -> ChatTurnV1 {
        ChatTurnV1 {
            role: ChatTurnRoleV1::Assistant,
            content: content.into(),
        }
    }

    #[test]
    fn history_validation_requires_alternating_turns_ending_with_user() {
        let valid = validate_chat_history(vec![
            user(" First question "),
            assistant(" Answer "),
            user(" Follow up "),
        ])
        .unwrap();
        assert_eq!(valid[0].content, "First question");
        assert_eq!(valid[2].content, "Follow up");

        for invalid in [
            vec![],
            vec![assistant("answer")],
            vec![user("question"), user("another")],
            vec![user("question"), assistant("answer")],
            vec![user("   ")],
        ] {
            assert_eq!(
                validate_chat_history(invalid).unwrap_err().code,
                "invalid_history"
            );
        }
        assert_eq!(
            validate_chat_history(vec![user("x".repeat(MAX_USER_MESSAGE_CHARS + 1))])
                .unwrap_err()
                .code,
            "invalid_history"
        );
    }

    #[test]
    fn history_trimming_keeps_the_latest_complete_pairs_and_current_user() {
        let turns = vec![
            user("old-user"),
            assistant("old-assistant"),
            user("new-user"),
            assistant("new-assistant"),
            user("current"),
        ];
        let retained = trim_history(&turns, 150);
        assert_eq!(
            retained,
            vec![
                user("new-user"),
                assistant("new-assistant"),
                user("current")
            ]
        );
        assert_eq!(trim_history(&turns, 7), vec![user("current")]);
    }

    #[test]
    fn final_answer_uses_successes_or_a_sanitized_retrieval_failure() {
        let failed = |tool_name: &str, code: &str| ChatToolResult {
            tool_name: tool_name.into(),
            arguments: json!({}),
            result: json!({ "ok": false, "error": { "code": code } }),
        };
        let successful = ChatToolResult {
            tool_name: "successful".into(),
            arguments: json!({ "selector_generated": "do not forward" }),
            result: json!({ "ok": true, "data": [] }),
        };

        let selected = tool_results_for_final_answer(&[
            failed("first_failure", "first"),
            successful.clone(),
            failed("last_failure", "last"),
        ]);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].tool_name, "successful");
        assert_eq!(selected[0].arguments, json!({}));

        let selected = tool_results_for_final_answer(&[
            failed("first_failure", "first"),
            failed("last_failure", "last"),
        ]);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].tool_name, "retrieval_status");
        assert_eq!(selected[0].arguments, json!({}));
        assert_eq!(selected[0].result["ok"], false);
        assert_eq!(selected[0].result["data_available"], false);
        assert_eq!(
            selected[0].result["message"],
            "The requested local data could not be retrieved."
        );
        let serialized = serde_json::to_string(&selected).unwrap();
        assert!(!serialized.contains("first_failure"));
        assert!(!serialized.contains("last_failure"));
        assert!(!serialized.contains("\"code\""));

        assert!(tool_results_for_final_answer(&[]).is_empty());
    }

    #[test]
    fn tool_dates_normalize_dates_and_iso_timestamps() {
        assert_eq!(normalize_tool_date(" 2026-05-04 "), "2026-05-04");
        assert_eq!(
            normalize_tool_date("2026-05-04T23:30:00-02:00"),
            "2026-05-05"
        );
        assert_eq!(normalize_tool_date("2026-05-04T12:30:45.123"), "2026-05-04");
        assert_eq!(normalize_tool_date("2026-05-04 12:30:45"), "2026-05-04");
        assert_eq!(normalize_tool_date("not-a-date"), "not-a-date");
    }

    #[test]
    fn chat_state_allows_one_workflow_and_cancels_between_runtime_requests() {
        let state = AiChatState::default();
        let (workflow_id, cancellation) = state.start().unwrap();
        assert_eq!(state.start().unwrap_err().code, "chat_busy");
        assert!(state.set_runtime_request(&workflow_id, Some("request-1".into())));
        assert_eq!(state.cancel(&workflow_id).as_deref(), Some("request-1"));
        assert!(cancellation.is_cancelled());
        assert_eq!(state.finish("stale"), None);
        assert_eq!(state.start().unwrap_err().code, "chat_busy");
        assert_eq!(state.finish(&workflow_id), Some(true));

        let (next_workflow_id, _) = state.start().unwrap();
        assert_eq!(state.finish(&next_workflow_id), Some(false));
    }

    #[tokio::test]
    async fn direct_workflows_use_standard_and_thinking_contracts_and_hide_selector_output() {
        let ((text, grounded), events, requests) = successful_workflow(
            vec![
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["hel".into(), "lo".into()]),
            ],
            false,
        )
        .await;
        assert_eq!(text, "hello");
        assert!(!grounded);
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].contract_version, "chat_tool_selection.v1");
        assert!(requests[0].structured);
        assert!(!requests[0].thinking);
        assert_eq!(requests[0].maximum_output_tokens, 512);
        assert_eq!(requests[1].contract_version, "chat.v1");
        assert!(!requests[1].thinking);
        assert_eq!(requests[1].maximum_output_tokens, 1024);

        let deltas = events
            .iter()
            .filter(|event| event["type"] == "text_delta")
            .map(|event| event["text"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(deltas, ["hel", "lo"]);
        assert_eq!(
            statuses(&events),
            [
                "routing",
                "queued",
                "loading",
                "routing",
                "queued",
                "responding"
            ]
        );
        assert!(
            event_position(&events, "status", Some("responding"))
                < event_position(&events, "text_delta", None)
        );

        let ((text, grounded), events, requests) = successful_workflow(
            vec![
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["precise answer".into()]),
            ],
            true,
        )
        .await;
        assert_eq!(text, "precise answer");
        assert!(!grounded);
        assert_eq!(requests[1].contract_version, "chat_thinking.v1");
        assert!(requests[1].thinking);
        assert_eq!(requests[1].maximum_output_tokens, 2048);
        assert_eq!(
            statuses(&events),
            [
                "routing",
                "queued",
                "loading",
                "routing",
                "queued",
                "thinking",
                "responding"
            ]
        );
        assert!(
            event_position(&events, "status", Some("thinking"))
                < event_position(&events, "status", Some("responding"))
        );
        assert!(
            event_position(&events, "status", Some("responding"))
                < event_position(&events, "text_delta", None)
        );
    }

    #[tokio::test]
    async fn small_talk_selector_response_avoids_data_retrieval() {
        let ((text, grounded), events, requests) = successful_workflow_for_turns(
            vec![
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["Hello! How can I help?".into()]),
            ],
            false,
            vec![user("Hi, what's up?")],
        )
        .await;

        assert_eq!(text, "Hello! How can I help?");
        assert!(!grounded);
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].contract_version, "chat_tool_selection.v1");
        assert!(requests[0].structured);
        assert_eq!(requests[1].contract_version, "chat.v1");
        assert!(!requests[1].structured);
        assert!(!events
            .iter()
            .any(|event| event["status"] == "retrieving_data"));
        assert_eq!(
            statuses(&events),
            [
                "routing",
                "queued",
                "loading",
                "routing",
                "queued",
                "responding"
            ]
        );
    }

    #[tokio::test]
    async fn follow_up_session_metrics_can_rediscover_the_session_before_answering() {
        let ((text, grounded), _, requests) = successful_workflow_for_turns(
            vec![
                MockAction::Succeed(vec![
                    r#"{"action":"list_sessions","start_date":"2026-01-01","end_date":"2026-01-01","limit":20}"#.into(),
                ]),
                MockAction::Succeed(vec![
                    r#"{"action":"calculate_session_lap_stats","session_id":"session-1"}"#.into(),
                ]),
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["Your fastest lap was 1:30.000.".into()]),
            ],
            false,
            vec![
                user("How many sessions did I have on January 1, 2026?"),
                assistant("You had one session on January 1, 2026."),
                user("What was my fastest lap in that session?"),
            ],
        )
        .await;

        assert_eq!(text, "Your fastest lap was 1:30.000.");
        assert!(grounded);
        assert_eq!(requests.len(), 4);
        assert!(requests[0]
            .messages
            .iter()
            .any(|message| message.contains("fastest lap in that session")));
        assert!(requests[1]
            .messages
            .iter()
            .any(|message| message.contains("session-1")));
        assert!(requests[2]
            .messages
            .iter()
            .any(|message| message.contains("best_lap_time_ms")));
        assert!(requests[3]
            .messages
            .iter()
            .any(|message| message.contains("\"best_lap_time_ms\":90000")));
    }

    #[tokio::test]
    async fn grounded_workflows_use_standard_and_thinking_contracts() {
        for (thinking, expected_contract, expected_tokens) in [
            (false, "chat_grounded.v1", 1024),
            (true, "chat_grounded_thinking.v1", 2048),
        ] {
            let ((text, grounded), _, requests) = successful_workflow(
                vec![
                    MockAction::Succeed(vec![
                        r#"{"action":"list_sessions","start_date":"2026-01-01","end_date":"2026-01-01","limit":1}"#.into(),
                    ]),
                    MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                    MockAction::Succeed(vec!["grounded answer".into()]),
                ],
                thinking,
            )
            .await;
            assert_eq!(text, "grounded answer");
            assert!(grounded);
            assert_eq!(requests.len(), 3);
            assert!(requests[..2].iter().all(|request| request.contract_version
                == "chat_tool_selection.v1"
                && request.structured
                && !request.thinking));
            assert_eq!(requests[2].contract_version, expected_contract);
            assert_eq!(requests[2].thinking, thinking);
            assert_eq!(requests[2].maximum_output_tokens, expected_tokens);
            assert!(requests[2]
                .messages
                .iter()
                .any(|message| message.contains("session-1")));
        }
    }

    #[tokio::test]
    async fn workflow_runs_three_tool_rounds_before_one_final_answer() {
        let ((text, grounded), events, requests) = successful_workflow(
            vec![
                MockAction::Succeed(vec![
                    r#"{"action":"list_sessions","start_date":"2026-01-01","end_date":"2026-01-01","limit":1}"#.into(),
                ]),
                MockAction::Succeed(vec![
                    r#"{"action":"calculate_session_lap_stats","session_id":"session-1"}"#.into(),
                ]),
                MockAction::Succeed(vec![
                    r#"{"action":"compare_laps","lap_ids":["lap-1","lap-2"]}"#.into(),
                ]),
                MockAction::Succeed(vec!["three-tool answer".into()]),
            ],
            false,
        )
        .await;

        assert_eq!(text, "three-tool answer");
        assert!(grounded);
        assert_eq!(requests.len(), 4);
        assert!(requests[..3]
            .iter()
            .all(|request| request.contract_version == "chat_tool_selection.v1"));
        assert_eq!(requests[3].contract_version, "chat_grounded.v1");
        assert_eq!(
            events
                .iter()
                .filter(|event| event["type"] == "text_delta")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn semantic_tool_errors_are_returned_to_the_selector_for_recovery() {
        let ((text, grounded), _, requests) = successful_workflow(
            vec![
                MockAction::Succeed(vec![
                    r#"{"action":"get_session_analysis","session_id":"missing"}"#.into(),
                ]),
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["No matching session was found.".into()]),
            ],
            false,
        )
        .await;

        assert_eq!(text, "No matching session was found.");
        assert!(grounded);
        assert!(requests[1]
            .messages
            .iter()
            .any(|message| message.contains("session_not_found")));
        assert!(!requests[2]
            .messages
            .iter()
            .any(|message| message.contains("session_not_found")));
        assert!(!requests[2]
            .messages
            .iter()
            .any(|message| message.contains(r#""session_id":"missing""#)));
        assert!(requests[2]
            .messages
            .iter()
            .any(|message| message.contains("The requested local data could not be retrieved.")));
    }

    #[tokio::test]
    async fn session_timestamp_arguments_are_normalized_before_querying() {
        let ((text, grounded), _, requests) = successful_workflow(
            vec![
                MockAction::Succeed(vec![
                    r#"{"action":"list_sessions","start_date":"2026-01-01T00:00:00Z","end_date":"2026-01-01T23:59:59Z","limit":1}"#.into(),
                ]),
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["One session was recorded today.".into()]),
            ],
            false,
        )
        .await;

        assert_eq!(text, "One session was recorded today.");
        assert!(grounded);
        assert_eq!(requests.len(), 3);
        assert!(requests[1]
            .messages
            .iter()
            .any(|message| message.contains("session-1")));
        assert!(requests[1]
            .messages
            .iter()
            .any(|message| message.contains("\"start_date\":\"2026-01-01\"")));
        assert!(!requests[1]
            .messages
            .iter()
            .any(|message| message.contains("invalid_date")));
        assert!(!requests[2]
            .messages
            .iter()
            .any(|message| message.contains("invalid_date")));
        assert!(!requests[2]
            .messages
            .iter()
            .any(|message| message.contains("2026-01-01T00:00:00Z")));
    }

    #[tokio::test]
    async fn recovered_tool_errors_and_arguments_are_excluded_from_the_final_request() {
        let ((text, grounded), _, requests) = successful_workflow(
            vec![
                MockAction::Succeed(vec![
                    r#"{"action":"get_session_analysis","session_id":"missing"}"#.into(),
                ]),
                MockAction::Succeed(vec![
                    r#"{"action":"list_sessions","start_date":"2026-01-01","end_date":"2026-01-01","limit":1}"#.into(),
                ]),
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["One session was recorded today.".into()]),
            ],
            false,
        )
        .await;

        assert_eq!(text, "One session was recorded today.");
        assert!(grounded);
        assert_eq!(requests.len(), 4);
        assert!(requests[1]
            .messages
            .iter()
            .any(|message| message.contains("session_not_found")));
        assert!(requests[3]
            .messages
            .iter()
            .any(|message| message.contains("session-1")));
        assert!(!requests[3]
            .messages
            .iter()
            .any(|message| message.contains("session_not_found")));
        assert!(!requests[3]
            .messages
            .iter()
            .any(|message| message.contains(r#""session_id":"missing""#)));
    }

    #[tokio::test]
    async fn chat_task_emits_authoritative_completed_cancelled_and_error_events() {
        let (runtime, _) = chat_test_runtime([
            MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
            MockAction::Succeed(vec!["complete".into()]),
        ]);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let (channel, events) = recording_channel(|_| Ok(()));
        run_chat_task(
            &runtime,
            &chat_state,
            &workflow_connection(),
            workflow_id,
            cancellation,
            vec![user("Complete")],
            false,
            &channel,
        )
        .await;

        let events = events_snapshot(&events);
        let completed = events.last().unwrap();
        assert_eq!(completed["type"], "completed");
        assert_eq!(completed["text"], "complete");
        assert_eq!(completed["grounded"], false);
        assert_eq!(completed["thinkingMode"], false);

        let (next_workflow_id, _) = chat_state.start().unwrap();
        assert_eq!(chat_state.finish(&next_workflow_id), Some(false));

        let (runtime, _) = chat_test_runtime([
            MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
            MockAction::Succeed(vec!["cancel me".into()]),
        ]);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let cancellation_from_channel = cancellation.clone();
        let (channel, events) = recording_channel(move |event| {
            if event["type"] == "text_delta" {
                cancellation_from_channel.cancel();
            }
            Ok(())
        });
        run_chat_task(
            &runtime,
            &chat_state,
            &workflow_connection(),
            workflow_id,
            cancellation,
            vec![user("Cancel")],
            false,
            &channel,
        )
        .await;

        assert_eq!(
            events_snapshot(&events).last().unwrap()["type"],
            "cancelled"
        );

        let (next_workflow_id, _) = chat_state.start().unwrap();
        assert_eq!(chat_state.finish(&next_workflow_id), Some(false));

        let (runtime, _) = chat_test_runtime([MockAction::Succeed(vec!["not-json".into()])]);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let (channel, events) = recording_channel(|_| Ok(()));
        run_chat_task(
            &runtime,
            &chat_state,
            &workflow_connection(),
            workflow_id,
            cancellation,
            vec![user("Fail")],
            false,
            &channel,
        )
        .await;

        let error = events_snapshot(&events).last().cloned().unwrap();
        assert_eq!(error["type"], "error");
        assert_eq!(error["error"]["code"], "generation_failed");

        let (next_workflow_id, _) = chat_state.start().unwrap();
        assert_eq!(chat_state.finish(&next_workflow_id), Some(false));
    }

    async fn cancel_during_generation(actions: Vec<MockAction>, generation_count: usize) {
        let (runtime, control) = chat_test_runtime(actions);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let (channel, _) = recording_channel(|_| Ok(()));
        let db_connection = workflow_connection();

        let runner = run_chat_workflow(
            &runtime,
            &chat_state,
            &db_connection,
            &workflow_id,
            cancellation,
            vec![user("Cancel this")],
            false,
            &channel,
        );
        let cancel = async {
            let waiting_control = Arc::clone(&control);
            tokio::task::spawn_blocking(move || {
                waiting_control.wait_for_generation_count(generation_count)
            })
            .await
            .unwrap();
            let runtime_request_id = chat_state.cancel(&workflow_id).unwrap();
            runtime.cancel_request(&runtime_request_id).unwrap();
            control.wake();
        };
        let (result, ()) = tokio::join!(runner, cancel);

        assert_cancelled(result);
        assert_eq!(chat_state.finish(&workflow_id), Some(true));
    }

    #[tokio::test]
    async fn cancellation_works_before_and_during_selector_and_final_generation() {
        let (runtime, _) = chat_test_runtime([]);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        cancellation.cancel();
        let (channel, _) = recording_channel(|_| Ok(()));
        assert_cancelled(
            run_chat_workflow(
                &runtime,
                &chat_state,
                &workflow_connection(),
                &workflow_id,
                cancellation,
                vec![user("Already cancelled")],
                false,
                &channel,
            )
            .await,
        );
        assert_eq!(chat_state.finish(&workflow_id), Some(true));

        cancel_during_generation(vec![MockAction::WaitForCancellation], 1).await;
        cancel_during_generation(
            vec![
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::WaitForCancellation,
            ],
            2,
        )
        .await;
    }

    #[tokio::test]
    async fn cancellation_during_retrieval_and_completion_wins_the_race() {
        let (runtime, _) = chat_test_runtime([MockAction::Succeed(vec![
            r#"{"action":"list_sessions","start_date":"2026-01-01","end_date":"2026-01-01","limit":1}"#.into(),
        ])]);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let cancellation_from_channel = cancellation.clone();
        let (channel, _) = recording_channel(move |event| {
            if event["type"] == "status" && event["status"] == "retrieving_data" {
                cancellation_from_channel.cancel();
            }
            Ok(())
        });
        assert_cancelled(
            run_chat_workflow(
                &runtime,
                &chat_state,
                &workflow_connection(),
                &workflow_id,
                cancellation,
                vec![user("Retrieve then stop")],
                false,
                &channel,
            )
            .await,
        );
        assert_eq!(chat_state.finish(&workflow_id), Some(true));

        let (runtime, _) = chat_test_runtime([
            MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
            MockAction::Succeed(vec!["final text".into()]),
        ]);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let cancellation_from_channel = cancellation.clone();
        let (channel, _) = recording_channel(move |event| {
            if event["type"] == "text_delta" {
                cancellation_from_channel.cancel();
            }
            Ok(())
        });

        assert_cancelled(
            run_chat_workflow(
                &runtime,
                &chat_state,
                &workflow_connection(),
                &workflow_id,
                cancellation,
                vec![user("Stop on completion")],
                false,
                &channel,
            )
            .await,
        );
        assert_eq!(chat_state.finish(&workflow_id), Some(true));
    }

    async fn cancel_when_status_is_emitted(
        actions: Vec<MockAction>,
        thinking_mode: bool,
        target_status: &'static str,
    ) {
        let (runtime, _) = chat_test_runtime(actions);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let cancellation_from_channel = cancellation.clone();
        let (channel, _) = recording_channel(move |event| {
            if event["type"] == "status" && event["status"] == target_status {
                cancellation_from_channel.cancel();
            }
            Ok(())
        });

        assert_cancelled(
            run_chat_workflow(
                &runtime,
                &chat_state,
                &workflow_connection(),
                &workflow_id,
                cancellation,
                vec![user("Cancel on status")],
                thinking_mode,
                &channel,
            )
            .await,
        );
        assert_eq!(chat_state.finish(&workflow_id), Some(true));
    }

    #[tokio::test]
    async fn cancellation_is_honored_in_queued_loading_thinking_and_responding_states() {
        for status in ["queued", "loading"] {
            cancel_when_status_is_emitted(
                vec![MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()])],
                false,
                status,
            )
            .await;
        }
        cancel_when_status_is_emitted(
            vec![
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["answer".into()]),
            ],
            true,
            "thinking",
        )
        .await;
        cancel_when_status_is_emitted(
            vec![
                MockAction::Succeed(vec![r#"{"action":"respond"}"#.into()]),
                MockAction::Succeed(vec!["answer".into()]),
            ],
            false,
            "responding",
        )
        .await;
    }

    #[tokio::test]
    async fn dropped_event_channel_cancels_the_workflow() {
        let (runtime, control) = chat_test_runtime([]);
        let chat_state = AiChatState::default();
        let (workflow_id, cancellation) = chat_state.start().unwrap();
        let (channel, _) =
            recording_channel(|_| Err(std::io::Error::other("frontend channel dropped").into()));

        assert_cancelled(
            run_chat_workflow(
                &runtime,
                &chat_state,
                &workflow_connection(),
                &workflow_id,
                cancellation,
                vec![user("Hello")],
                false,
                &channel,
            )
            .await,
        );
        assert!(control.requests().is_empty());
        assert_eq!(chat_state.finish(&workflow_id), Some(true));
    }

    #[test]
    fn oversized_tool_results_are_replaced_with_a_bounded_semantic_error() {
        let db_connection = workflow_connection();
        db_connection
            .lock()
            .unwrap()
            .execute(
                "UPDATE games SET name = ?1 WHERE id = 'game-1'",
                ["x".repeat(MAX_TOOL_RESULT_CHARS + 1)],
            )
            .unwrap();

        let result = execute_tool(
            &db_connection,
            ChatToolSelectionV1::ListSessions {
                start_date: "2026-01-01".into(),
                end_date: "2026-01-01".into(),
                limit: 1,
            },
        )
        .unwrap();
        assert_eq!(result.result["ok"], false);
        assert_eq!(result.result["error"]["code"], "result_too_large");
        assert!(serde_json::to_string(&result).unwrap().chars().count() < MAX_TOOL_RESULT_CHARS);
    }

    #[test]
    fn internal_database_tool_errors_terminate_execution() {
        let db_connection = workflow_connection();
        db_connection
            .lock()
            .unwrap()
            .execute("DROP TABLE sessions", [])
            .unwrap();

        let error = execute_tool(
            &db_connection,
            ChatToolSelectionV1::ListSessions {
                start_date: "2026-01-01".into(),
                end_date: "2026-01-01".into(),
                limit: 1,
            },
        )
        .unwrap_err();
        match error {
            WorkflowEnd::Error(error) => {
                assert_eq!(error.code, "database_error");
                assert_eq!(
                    error.message,
                    "The requested local data could not be retrieved."
                );
                assert!(!error.message.contains("sessions"));
            }
            WorkflowEnd::Cancelled => panic!("database failure was reported as cancellation"),
        }
    }
}
