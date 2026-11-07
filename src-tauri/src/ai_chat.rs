use std::sync::{Arc, Mutex};

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{ipc::Channel, AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::local_ai::prompts::{
    build_chat_grounded_request_v1, build_chat_request_v1, build_chat_thinking_request_v1,
    build_chat_tool_selection_request_v1, parse_chat_tool_selection_output_v1,
    ChatGroundedPromptInputV1, ChatPromptInputV1, ChatToolResultV1, ChatToolSelectionPromptInputV1,
    ChatToolSelectionV1, ChatTurnRoleV1, ChatTurnV1,
};
use crate::local_ai::{AiEngineError, AiGenerationEvent, AiGenerationRequest, LocalAiState};
use crate::query::ai_chat::{self, ChatToolQueryError};
use crate::structs::AppState;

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
        let mut active = self.active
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
        let mut active = self.active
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
        let active = self.active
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
        let mut active = self.active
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
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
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
    state: State<'_, AppState>,
    chat_state: State<'_, AiChatState>,
    turns: Vec<ChatTurnV1>,
    thinking_mode: bool,
    on_event: Channel<AiChatEvent>,
) -> Result<String, AiEngineError> {
    let turns = validate_chat_history(turns)?;
    let (workflow_id, cancellation) = chat_state.start()?;
    let db_connection = Arc::clone(&state.db_connection);
    let task_workflow_id = workflow_id.clone();

    tauri::async_runtime::spawn(async move {
        let ai_state = app_handle.state::<LocalAiState>();
        let chat_state = app_handle.state::<AiChatState>();
        run_chat_task(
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
    ai_state: &LocalAiState,
    chat_state: &AiChatState,
    db_connection: &Arc<Mutex<Connection>>,
    workflow_id: &str,
    cancellation: CancellationToken,
    turns: Vec<ChatTurnV1>,
    thinking_mode: bool,
    on_event: &Channel<AiChatEvent>,
) -> Result<(String, bool), WorkflowEnd> {
    let current_time_utc = Utc::now().to_rfc3339();
    send_event(
        on_event,
        &cancellation,
        AiChatEvent::Status {
            workflow_id: workflow_id.to_string(),
            status: AiChatWorkflowStatus::Routing,
        },
    )?;

    let mut tool_results = Vec::new();
    for _ in 0..MAX_TOOL_SELECTION_ITERATIONS {
        ensure_not_cancelled(&cancellation)?;
        let (prompt_turns, prompt_results) =
            prompt_context_within_budget(&turns, &tool_results, &current_time_utc);
        let selection_request =
            build_chat_tool_selection_request_v1(&ChatToolSelectionPromptInputV1 {
                current_time_utc: current_time_utc.clone(),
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
            RequestVisibility::Selection,
        )
            .await?;
        let selection = parse_chat_tool_selection_output_v1(&selection_text)?;
        if matches!(selection, ChatToolSelectionV1::Respond {}) {
            break;
        }

        send_event(
            on_event,
            &cancellation,
            AiChatEvent::Status {
                workflow_id: workflow_id.to_string(),
                status: AiChatWorkflowStatus::RetrievingData,
            },
        )?;
        let tool_result = execute_tool(db_connection, selection)?;
        tool_results.push(tool_result);
    }

    ensure_not_cancelled(&cancellation)?;
    let is_grounded = !tool_results.is_empty();
    let final_tool_results = tool_results_for_final_answer(&tool_results);
    let (prompt_turns, prompt_results) =
        prompt_context_within_budget(&turns, &final_tool_results, &current_time_utc);
    let final_request = if is_grounded {
        build_chat_grounded_request_v1(
            &ChatGroundedPromptInputV1 {
                current_time_utc,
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
 * Selects the tool results that are safe and relevant for the user-visible answer.
 *
 * Routing receives every result so it can recover from semantic errors. The final
 * answer receives only successful results when recovery succeeded. If no call
 * succeeded, it receives only the latest failure so the model can explain the
 * unavailable data without narrating the complete retry history.
 */
fn tool_results_for_final_answer(tool_results: &[ChatToolResultV1]) -> Vec<ChatToolResultV1> {
    let successful = tool_results
        .iter()
        .filter(|tool_result| {
            tool_result.result.get("ok").and_then(Value::as_bool) == Some(true)
        })
        .map(|tool_result| ChatToolResultV1 {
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
        vec![ChatToolResultV1 {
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

/** Converts a date or ISO timestamp emitted by the selector into a UTC calendar date. */
fn normalize_tool_date(value: &str) -> String {
    let value = value.trim();
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return date.to_string();
    }
    if let Ok(timestamp) = DateTime::parse_from_rfc3339(value) {
        return timestamp.with_timezone(&Utc).date_naive().to_string();
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"] {
        if let Ok(timestamp) = NaiveDateTime::parse_from_str(value, format) {
            return timestamp.date().to_string();
        }
    }

    value.to_string()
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
    visibility: RequestVisibility,
) -> Result<String, WorkflowEnd> {
    ensure_not_cancelled(cancellation)?;
    let request_handle = ai_state.submit(request)?;
    let request_id = request_handle.request_id.clone();
    let mut events = request_handle.event_receiver;

    if !chat_state.set_runtime_request(workflow_id, Some(request_id.clone()))
    {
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
fn execute_tool(
    db_connection: &Arc<Mutex<Connection>>,
    selection: ChatToolSelectionV1,
) -> Result<ChatToolResultV1, WorkflowEnd> {
    let (tool_name, arguments, result) = {
        let conn = db_connection.lock().map_err(|_| {
            WorkflowEnd::Error(AiEngineError::new(
                "database_error",
                "The local database is temporarily unavailable.",
                true,
            ))
        })?;
        match selection {
            ChatToolSelectionV1::Respond {} => {
                return Err(WorkflowEnd::Error(AiEngineError::new(
                "invalid_tool_action",
                "The chat workflow attempted to execute a response action as a tool.",
                false,
                )));
            },
            ChatToolSelectionV1::ListSessions {
                start_date,
                end_date,
                limit,
            } => {
                let start_date = normalize_tool_date(&start_date);
                let end_date = normalize_tool_date(&end_date);
                (
                    "list_sessions",
                    json!({ "start_date": start_date, "end_date": end_date, "limit": limit }),
                    tool_query_result(ai_chat::list_sessions(
                        &conn,
                        &start_date,
                        &end_date,
                        limit,
                    ))?,
                )
            }
            ChatToolSelectionV1::GetSessionAnalysis { session_id } => (
                "get_session_analysis",
                json!({ "session_id": session_id }),
                tool_query_result(ai_chat::get_session_analysis(&conn, &session_id))?,
            ),
            ChatToolSelectionV1::CalculateSessionLapStats { session_id } => (
                "calculate_session_lap_stats",
                json!({ "session_id": session_id }),
                tool_query_result(ai_chat::calculate_session_lap_stats(&conn, &session_id))?,
            ),
            ChatToolSelectionV1::CompareSessions { session_ids } => (
                "compare_sessions",
                json!({ "session_ids": session_ids }),
                tool_query_result(ai_chat::compare_sessions(&conn, &session_ids))?,
            ),
            ChatToolSelectionV1::CompareLaps { lap_ids } => (
                "compare_laps",
                json!({ "lap_ids": lap_ids }),
                tool_query_result(ai_chat::compare_laps(&conn, &lap_ids))?,
            ),
            ChatToolSelectionV1::GetActiveTrainingPlans { limit } => (
                "get_active_training_plans",
                json!({ "limit": limit }),
                tool_query_result(ai_chat::get_active_training_plans(&conn, limit))?,
            ),
        }
    };

    let mut tool_result = ChatToolResultV1 {
        tool_name: tool_name.to_string(),
        arguments,
        result,
    };
    let size = serde_json::to_string(&tool_result)
        .map_err(|_| {
            WorkflowEnd::Error(AiEngineError::new(
                "serialization_failed",
                "The local tool result could not be prepared.",
                true,
            ))
        })?
        .chars()
        .count();

    if size > MAX_TOOL_RESULT_CHARS {
        tool_result.result = json!({
            "ok": false,
            "error": {
                "code": "result_too_large",
                "message": "The requested tool result was too large to include safely."
            }
        });
    }

    Ok(tool_result)
}

/**
 * Converts the result of a tool query into a standardized JSON format.
 * Returns an error if the query failed internally.
 */
fn tool_query_result(result: Result<Value, ChatToolQueryError>) -> Result<Value, WorkflowEnd> {
    match result {
        Ok(value) => Ok(json!({ "ok": true, "data": value })),
        Err(error) if !error.internal => Ok(json!({
            "ok": false,
            "error": { "code": error.code, "message": error.message }
        })),
        Err(error) => Err(WorkflowEnd::Error(AiEngineError::new(
            error.code,
            "The requested local data could not be retrieved.",
            true,
        ))),
    }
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
    tool_results: &[ChatToolResultV1],
    current_time_utc: &str,
) -> (Vec<ChatTurnV1>, Vec<ChatToolResultV1>) {
    let latest = turns.last()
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
    tool_results: &[ChatToolResultV1],
) -> usize {
    #[derive(Serialize)]
    struct PromptData<'a> {
        current_time_utc: &'a str,
        turns: &'a [ChatTurnV1],
        tool_results: &'a [ChatToolResultV1],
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
    let latest = turns.last()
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
mod tests {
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
    fn recording_channel<F>(
        hook: F,
    ) -> (Channel<AiChatEvent>, Arc<Mutex<Vec<Value>>>)
    where
        F: Fn(&Value) -> tauri::Result<()> + Send + Sync + 'static,
    {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured_events = Arc::clone(&events);
        let channel = Channel::new(move |body| {
            let json = match body {
                InvokeResponseBody::Json(json) => json,
                InvokeResponseBody::Raw(bytes) => String::from_utf8(bytes).map_err(|error| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, error)
                })?,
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
        let failed = |tool_name: &str, code: &str| ChatToolResultV1 {
            tool_name: tool_name.into(),
            arguments: json!({}),
            result: json!({ "ok": false, "error": { "code": code } }),
        };
        let successful = ChatToolResultV1 {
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
        assert_eq!(
            normalize_tool_date("2026-05-04T12:30:45.123"),
            "2026-05-04"
        );
        assert_eq!(
            normalize_tool_date("2026-05-04 12:30:45"),
            "2026-05-04"
        );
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
            ["routing", "queued", "loading", "routing", "queued", "responding"]
        );
        assert!(event_position(&events, "status", Some("responding"))
            < event_position(&events, "text_delta", None));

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
            ["routing", "queued", "loading", "routing", "queued", "thinking", "responding"]
        );
        assert!(event_position(&events, "status", Some("thinking"))
            < event_position(&events, "status", Some("responding")));
        assert!(event_position(&events, "status", Some("responding"))
            < event_position(&events, "text_delta", None));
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
            ["routing", "queued", "loading", "routing", "queued", "responding"]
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
            assert!(requests[..2]
                .iter()
                .all(|request| request.contract_version == "chat_tool_selection.v1"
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
        assert!(requests[2].messages.iter().any(|message| message
            .contains("The requested local data could not be retrieved.")));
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

        assert_eq!(events_snapshot(&events).last().unwrap()["type"], "cancelled");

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
        let (channel, _) = recording_channel(|_| {
            Err(std::io::Error::other("frontend channel dropped").into())
        });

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
