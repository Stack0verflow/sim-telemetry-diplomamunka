use chrono::Utc;
use futures_util::StreamExt;
use reqwest::{
    header::{CONTENT_RANGE, RANGE},
    redirect::Policy,
    Client, StatusCode,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    future::Future,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use sysinfo::Disks;
use tauri::{ipc::Channel, AppHandle, Manager, State};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use crate::local_ai::LocalAiState;

const MODEL_CREATOR: &str = "Qwen / Alibaba Cloud";
const MODEL_FORMAT: &str = "GGUF";
const MODEL_QUANTIZATION: &str = "Q4_K_M";
const MODEL_LICENSE: &str = "Apache-2.0";
const DEFAULT_MODEL_ID: &str = "qwen3.5-4b-q4-k-m";

/** Identifies the product tier presented for a supported local AI model. */
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelTier {
    Lightweight,
    Balanced,
    Large,
}

/** Immutable metadata for one supported local AI model artifact. */
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ModelDescriptor {
    pub id: &'static str,
    pub display_name: &'static str,
    pub creator: &'static str,
    pub parameter_count: &'static str,
    pub tier: ModelTier,
    pub format: &'static str,
    pub quantization: &'static str,
    pub license: &'static str,
    pub file_name: &'static str,
    pub download_size: u64,
    pub sha256: &'static str,
    pub source_revision: &'static str,
    pub source_url: &'static str,
    pub repository_url: &'static str,
    pub notice_text: &'static str,
}

/** Immutable provenance for one catalogue model artifact. */
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModelProvenance {
    pub model_id: String,
    pub model_revision: String,
    pub model_sha256: String,
    pub quantization: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SelectedModelIdentity {
    pub model_id: String,
    pub model_revision: String,
    pub model_sha256: String,
    pub quantization: String,
    pub model_path: PathBuf,
}

impl SelectedModelIdentity {
    pub(crate) fn provenance(&self) -> ModelProvenance {
        ModelProvenance {
            model_id: self.model_id.clone(),
            model_revision: self.model_revision.clone(),
            model_sha256: self.model_sha256.clone(),
            quantization: self.quantization.clone(),
        }
    }
}

impl ModelDescriptor {
    pub(crate) fn provenance(&self) -> ModelProvenance {
        ModelProvenance {
            model_id: self.id.to_string(),
            model_revision: self.source_revision.to_string(),
            model_sha256: self.sha256.to_string(),
            quantization: self.quantization.to_string(),
        }
    }
}

/** The complete, ordered catalogue of local AI model artifacts supported by the application. */
const MODEL_CATALOG: [ModelDescriptor; 3] = [
    ModelDescriptor {
        id: "qwen3.5-2b-q4-k-m",
        display_name: "Qwen3.5-2B",
        creator: MODEL_CREATOR,
        parameter_count: "2B",
        tier: ModelTier::Lightweight,
        format: MODEL_FORMAT,
        quantization: MODEL_QUANTIZATION,
        license: MODEL_LICENSE,
        file_name: "Qwen3.5-2B-Q4_K_M.gguf",
        download_size: 1_270_808_032,
        sha256: "0bfe35afc9f05b7fac3fa04925e051ac7939a42a8a17ea11afc99701bea826cc",
        source_revision: "56333c501c47bc68882166afadf207cb14b2275e",
        source_url: "https://huggingface.co/Qwen/Qwen3.5-2B",
        repository_url: "https://huggingface.co/lmstudio-community/Qwen3.5-2B-GGUF",
        notice_text: include_str!("../licenses/MODEL-NOTICE-QWEN3.5-2B.txt"),
    },
    ModelDescriptor {
        id: DEFAULT_MODEL_ID,
        display_name: "Qwen3.5-4B",
        creator: MODEL_CREATOR,
        parameter_count: "4B",
        tier: ModelTier::Balanced,
        format: MODEL_FORMAT,
        quantization: MODEL_QUANTIZATION,
        license: MODEL_LICENSE,
        file_name: "Qwen3.5-4B-Q4_K_M.gguf",
        download_size: 2_707_513_696,
        sha256: "25082a7dd3776cc3c741c6347d3bd04523f05796607b3fbc32fa3a25dfa1418c",
        source_revision: "f9f88ac3e234be915e23811a6d28ea287bdb927e",
        source_url: "https://huggingface.co/Qwen/Qwen3.5-4B",
        repository_url: "https://huggingface.co/lmstudio-community/Qwen3.5-4B-GGUF",
        notice_text: include_str!("../licenses/MODEL-NOTICE-QWEN3.5-4B.txt"),
    },
    ModelDescriptor {
        id: "qwen3.5-9b-q4-k-m",
        display_name: "Qwen3.5-9B",
        creator: MODEL_CREATOR,
        parameter_count: "9B",
        tier: ModelTier::Large,
        format: MODEL_FORMAT,
        quantization: MODEL_QUANTIZATION,
        license: MODEL_LICENSE,
        file_name: "Qwen3.5-9B-Q4_K_M.gguf",
        download_size: 5_627_044_256,
        sha256: "cd76ec205963b3b33350093e6904d9de16c4e666fd104e1f632d25c7f15f2a13",
        source_revision: "d9006465af6fc714af653e381fbfa55ead5af84b",
        source_url: "https://huggingface.co/Qwen/Qwen3.5-9B",
        repository_url: "https://huggingface.co/lmstudio-community/Qwen3.5-9B-GGUF",
        notice_text: include_str!("../licenses/MODEL-NOTICE-QWEN3.5-9B.txt"),
    },
];

/** Returns the supported local AI model catalogue in stable display order. */
pub(crate) fn model_catalog() -> &'static [ModelDescriptor] {
    &MODEL_CATALOG
}

/** Finds one supported local AI model by its stable application identifier. */
pub(crate) fn model_by_id(model_id: &str) -> Option<&'static ModelDescriptor> {
    model_catalog().iter().find(|model| model.id == model_id)
}

/** Returns the default local AI model's descriptor. */
fn default_model() -> &'static ModelDescriptor {
    model_by_id(DEFAULT_MODEL_ID).expect("the default local model must exist in the catalogue")
}

/** Resolves an exact model ID through the compiled catalogue. */
fn require_model(model_id: &str) -> Result<&'static ModelDescriptor, ModelManagerError> {
    model_by_id(model_id).ok_or_else(|| {
        ModelManagerError::new(
            "invalid_model_id",
            "The requested local AI model is not supported",
        )
    })
}

const INSTALL_METADATA_SCHEMA_VERSION: u32 = 1;
const LOCATION_PREFERENCE_SCHEMA_VERSION: u32 = 1;
const LOCATION_PREFERENCE_FILE_NAME: &str = "model-location.json";
/** The minimum free space to leave on disk when installing the model, in bytes */
const FREE_SPACE_SAFETY_MARGIN: u64 = 256 * 1024 * 1024;
const MAX_DOWNLOAD_ATTEMPTS: usize = 3;

/**
 * Represents the installation status of a local model.
 *
 * # Variants
 * - `NotInstalled`: The model is not installed yet.
 * - `Partial`: The model is partially installed.
 * - `Downloading`: The model is currently being downloaded.
 * - `Verifying`: The model is being verified.
 * - `Cancelling`: The installation is being cancelled.
 * - `Installed`: The model is successfully installed.
 * - `Corrupt`: The model installation is corrupt.
 */
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalModelStatus {
    NotInstalled,
    Partial,
    Downloading,
    Verifying,
    Cancelling,
    Installed,
    Corrupt,
}

#[derive(Clone, Debug, Serialize)]
pub struct LocalModelInfo {
    pub model_id: String,
    pub tier: ModelTier,
    pub display_name: String,
    pub creator: String,
    pub parameter_count: String,
    pub format: String,
    pub quantization: String,
    pub license: String,
    pub source_url: String,
    pub artifact_url: String,
    pub license_url: String,
    pub source_revision: String,
    pub sha256: String,
    pub expected_size_bytes: u64,
    pub installed_size_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub available_space_bytes: Option<u64>,
    pub install_directory: String,
    pub model_path: String,
    pub installed_at: Option<String>,
    pub status: LocalModelStatus,
}

#[derive(Clone, Debug, Serialize)]
pub struct LocalModelCatalogInfo {
    pub selected_model_id: String,
    pub install_base_directory: String,
    pub models: Vec<LocalModelInfo>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelInstallEvent {
    pub model_id: String,
    pub status: LocalModelStatus,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct ModelManagerError {
    pub code: String,
    pub message: String,
}

impl ModelManagerError {
    /** Creates a new `ModelManagerError` instance with the given code and message. */
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }

    /** Creates a `ModelManagerError` for I/O errors with the given context and error message. */
    fn io(context: &str, error: impl std::fmt::Display) -> Self {
        Self::new("filesystem_error", format!("{context}: {error}"))
    }

    /** Creates a `ModelManagerError` indicating that the operation was cancelled. */
    fn cancelled() -> Self {
        Self::new("cancelled", "Model installation was cancelled")
    }
}

#[derive(Clone, Debug)]
struct OperationProgress {
    status: LocalModelStatus,
    downloaded_bytes: u64,
}

struct InstallOperation {
    model_id: &'static str,
    total_bytes: u64,
    cancellation: CancellationToken,
    progress: Mutex<OperationProgress>,
}

impl InstallOperation {
    /** Creates a new `InstallOperation` with the given initial downloaded bytes. */
    fn new(model: &'static ModelDescriptor, downloaded_bytes: u64) -> Self {
        Self {
            model_id: model.id,
            total_bytes: model.download_size,
            cancellation: CancellationToken::new(),
            progress: Mutex::new(OperationProgress {
                status: LocalModelStatus::Downloading,
                downloaded_bytes,
            }),
        }
    }

    /** Returns a snapshot of the current operation progress. */
    fn snapshot(&self) -> OperationProgress {
        self.progress
            .lock()
            .map(|progress| progress.clone())
            .unwrap_or(OperationProgress {
                status: LocalModelStatus::Corrupt,
                downloaded_bytes: 0,
            })
    }

    /** Updates the operation progress and sends an event to the provided channel. */
    fn update(
        &self,
        status: LocalModelStatus,
        downloaded_bytes: u64,
        on_event: &Channel<ModelInstallEvent>,
    ) {
        if let Ok(mut progress) = self.progress.lock() {
            progress.status = status.clone();
            progress.downloaded_bytes = downloaded_bytes;
        }

        let _ = on_event.send(ModelInstallEvent {
            model_id: self.model_id.to_string(),
            status,
            downloaded_bytes,
            total_bytes: self.total_bytes,
        });
    }

    /** Returns whether this operation belongs to the provided model. */
    fn matches_model(&self, model: &ModelDescriptor) -> bool {
        self.model_id == model.id
    }
}

#[derive(Default)]
pub struct LocalModelState {
    active_install: Mutex<Option<Arc<InstallOperation>>>,
    lifecycle_operation: tokio::sync::Mutex<()>,
}

#[derive(Clone, Debug)]
struct ModelPaths {
    directory: PathBuf,
    model: PathBuf,
    partial: PathBuf,
    install_metadata: PathBuf,
    install_metadata_temporary: PathBuf,
    partial_metadata: PathBuf,
    license: PathBuf,
    notice: PathBuf,
}

impl ModelPaths {
    /** Creates a `ModelPaths` instance from the given directory. */
    fn from_directory(directory: PathBuf, model: &ModelDescriptor) -> Self {
        Self {
            model: directory.join(model.file_name),
            partial: directory.join(format!("{}.part", model.file_name)),
            install_metadata: directory.join("install.json"),
            install_metadata_temporary: directory.join("install.json.tmp"),
            partial_metadata: directory.join("download.json"),
            license: directory.join("LICENSE-QWEN.txt"),
            notice: directory.join("MODEL-NOTICE.txt"),
            directory,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct ArtifactMetadata {
    schema_version: u32,
    model_id: String,
    source_revision: String,
    file_name: String,
    expected_size_bytes: u64,
    sha256: String,
    installed_at: Option<String>,
}

/** Represents the local AI model installation and selection preferences. */
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
struct ModelPreference {
    schema_version: u32,
    base_directory: String,
    selected_model_id: String,
}

impl ArtifactMetadata {
    /** Returns the current artifact metadata for the model. */
    fn current(model: &ModelDescriptor, installed_at: Option<String>) -> Self {
        Self {
            schema_version: INSTALL_METADATA_SCHEMA_VERSION,
            model_id: model.id.to_string(),
            source_revision: model.source_revision.to_string(),
            file_name: model.file_name.to_string(),
            expected_size_bytes: model.download_size,
            sha256: model.sha256.to_string(),
            installed_at,
        }
    }

    /** Checks if the metadata matches the provided supported model. */
    fn matches_model(&self, model: &ModelDescriptor) -> bool {
        self.schema_version == INSTALL_METADATA_SCHEMA_VERSION
            && self.model_id == model.id
            && self.source_revision == model.source_revision
            && self.file_name == model.file_name
            && self.expected_size_bytes == model.download_size
            && self.sha256.eq_ignore_ascii_case(model.sha256)
    }
}

#[derive(Debug)]
struct FileState {
    status: LocalModelStatus,
    installed_size_bytes: Option<u64>,
    downloaded_bytes: u64,
    installed_at: Option<String>,
}

fn model_download_url(model: &ModelDescriptor) -> String {
    format!(
        "{}/resolve/{}/{}",
        model.repository_url, model.source_revision, model.file_name
    )
}

fn model_artifact_url(model: &ModelDescriptor) -> String {
    format!(
        "{}/blob/{}/{}",
        model.repository_url, model.source_revision, model.file_name
    )
}

fn model_license_url(model: &ModelDescriptor) -> String {
    format!("{}/blob/main/LICENSE", model.source_url)
}

#[tauri::command]
pub fn get_local_models(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
) -> Result<LocalModelCatalogInfo, ModelManagerError> {
    build_model_catalog_info(&app_handle, state.inner())
}

#[tauri::command]
pub async fn set_local_model_installation_base(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    ai_state: State<'_, LocalAiState>,
    base_directory: String,
) -> Result<LocalModelCatalogInfo, ModelManagerError> {
    // try to acquire the lifecycle lock to ensure no other model operation is in progress
    let _lifecycle_guard = state.lifecycle_operation.try_lock().map_err(|_| {
        ModelManagerError::new(
            "operation_in_progress",
            "Another model operation is already in progress",
        )
    })?;

    let selected_base = validate_installation_base(&base_directory)?;
    let current_base = installation_base_directory(&app_handle)?;
    let current_catalog = build_model_catalog_info(&app_handle, state.inner())?;

    if paths_refer_to_same_directory(&selected_base, &current_base) {
        return Ok(current_catalog);
    }

    if managed_model_files_present(&current_base) {
        return Err(ModelManagerError::new(
            "model_files_present",
            "Remove all existing local model files before changing the installation location",
        ));
    }

    update_model_preference(
        &location_preference_path(&app_handle)?,
        default_installation_base(&app_handle)?,
        |preference| {
            preference.base_directory = selected_base.to_string_lossy().into_owned();
        },
    )?;

    let catalog = build_model_catalog_info(&app_handle, state.inner())?;
    let (selected_identity, selected_installed) = selected_model_runtime_state(&app_handle)?;
    ai_state.set_selected_model(&selected_identity.provenance(), selected_installed);

    Ok(catalog)
}

#[tauri::command]
pub async fn uninstall_local_model(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    ai_state: State<'_, LocalAiState>,
    model_id: String,
) -> Result<LocalModelCatalogInfo, ModelManagerError> {
    let model = require_model(&model_id)?;
    let _lifecycle_guard = state.lifecycle_operation.try_lock().map_err(|_| {
        ModelManagerError::new(
            "operation_in_progress",
            "Another model operation is already in progress",
        )
    })?;

    if active_operation(state.inner()).is_some() {
        return Err(ModelManagerError::new(
            "operation_in_progress",
            "Cancel the active model installation before removing its files",
        ));
    }

    let selected = selected_model(&app_handle)?;
    let is_selected = selected.id == model.id;
    let paths = model_paths(&app_handle, model)?;
    uninstall_model_at_paths(
        &paths,
        is_selected,
        || async {
            ai_state.unload_if_idle().await.map_err(|error| {
                ModelManagerError::new(
                    &error.code,
                    "The local AI runtime could not be unloaded. The model files were retained.",
                )
            })
        },
        || model_runtime_state(&app_handle, model).map(|(_, available)| available),
        |available| ai_state.set_selected_model(&model.provenance(), available),
    )
    .await?;

    tracing::info!(model_id = model.id, "Local AI model uninstalled");

    build_model_catalog_info(&app_handle, state.inner())
}

/** Removes one model while coordinating the selected model's runtime lifecycle. */
async fn uninstall_model_at_paths<Unload, UnloadFuture, ResolveAvailability, SetAvailability>(
    paths: &ModelPaths,
    is_selected: bool,
    unload_if_idle: Unload,
    resolve_selected_availability: ResolveAvailability,
    mut set_selected_availability: SetAvailability,
) -> Result<(), ModelManagerError>
where
    Unload: FnOnce() -> UnloadFuture,
    UnloadFuture: Future<Output = Result<(), ModelManagerError>>,
    ResolveAvailability: FnOnce() -> Result<bool, ModelManagerError>,
    SetAvailability: FnMut(bool),
{
    if is_selected {
        unload_if_idle().await?;
    }

    if let Err(error) = remove_managed_artifacts(paths) {
        if is_selected {
            set_selected_availability(resolve_selected_availability()?);
        }
        return Err(error);
    }

    if is_selected {
        set_selected_availability(false);
    }

    Ok(())
}

#[tauri::command]
pub fn cancel_local_model_install(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    model_id: String,
) -> Result<LocalModelCatalogInfo, ModelManagerError> {
    let model = require_model(&model_id)?;
    if let Some(operation) = active_operation(state.inner()) {
        if operation.matches_model(model) {
            operation.cancellation.cancel();
            if let Ok(mut progress) = operation.progress.lock() {
                progress.status = LocalModelStatus::Cancelling;
            }
        }
    }

    build_model_catalog_info(&app_handle, state.inner())
}

#[tauri::command]
pub async fn install_local_model(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    ai_state: State<'_, LocalAiState>,
    model_id: String,
    on_event: Channel<ModelInstallEvent>,
) -> Result<LocalModelCatalogInfo, ModelManagerError> {
    let model = require_model(&model_id)?;
    let _lifecycle_guard = state.lifecycle_operation.try_lock().map_err(|_| {
        ModelManagerError::new(
            "operation_in_progress",
            "Another model operation is already in progress",
        )
    })?;

    let current_info = build_model_info(&app_handle, state.inner(), model)?;
    if current_info.status == LocalModelStatus::Installed {
        return build_model_catalog_info(&app_handle, state.inner());
    }

    let paths = model_paths(&app_handle, model)?;

    let operation = Arc::new(InstallOperation::new(model, current_info.downloaded_bytes));
    {
        let mut active = state.active_install.lock().map_err(|_| {
            ModelManagerError::new("state_unavailable", "Model manager state is unavailable")
        })?;
        if active.is_some() {
            return Err(ModelManagerError::new(
                "operation_in_progress",
                "A model installation is already in progress",
            ));
        }
        *active = Some(operation.clone());
    }

    tracing::info!(
        model_id = model.id,
        resumed_bytes = current_info.downloaded_bytes,
        "Local AI model installation started"
    );

    let result = install_model(model, &paths, &operation, &on_event).await;

    // clear the active installation operation if it matches the current one
    if let Ok(mut active) = state.active_install.lock() {
        if active
            .as_ref()
            .is_some_and(|active_operation| Arc::ptr_eq(active_operation, &operation))
        {
            *active = None;
        }
    }

    // propagate any error from the installation process
    result?;

    let info = build_model_info(&app_handle, state.inner(), model)?;
    if selected_model(&app_handle)?.id == model.id {
        ai_state.set_selected_model(
            &model.provenance(),
            info.status == LocalModelStatus::Installed,
        );
    }

    tracing::info!(
        model_id = model.id,
        installed_size_bytes = ?info.installed_size_bytes,
        "Local AI model installation completed"
    );

    build_model_catalog_info(&app_handle, state.inner())
}

#[tauri::command]
pub async fn select_local_model(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    ai_state: State<'_, LocalAiState>,
    model_id: String,
) -> Result<LocalModelCatalogInfo, ModelManagerError> {
    let model = require_model(&model_id)?;
    let _lifecycle_guard = state.lifecycle_operation.try_lock().map_err(|_| {
        ModelManagerError::new(
            "operation_in_progress",
            "Another model operation is already in progress",
        )
    })?;
    let previous_model = selected_model(&app_handle)?;
    if previous_model.id == model.id {
        return build_model_catalog_info(&app_handle, state.inner());
    }

    let (target_identity, target_available) = model_runtime_state(&app_handle, model)?;
    if !target_available {
        return Err(ModelManagerError::new(
            "model_not_installed",
            "Install the local AI model before selecting it",
        ));
    }
    let (previous_identity, previous_available) = model_runtime_state(&app_handle, previous_model)?;

    ai_state
        .unload_if_idle()
        .await
        .map_err(|error| ModelManagerError::new(&error.code, error.message))?;

    let preference_result = update_model_preference(
        &location_preference_path(&app_handle)?,
        default_installation_base(&app_handle)?,
        |preference| preference.selected_model_id = model.id.to_string(),
    );
    if let Err(error) = preference_result {
        ai_state.set_selected_model(&previous_identity.provenance(), previous_available);
        return Err(error);
    }

    let (persisted_identity, persisted_available) = match selected_model_runtime_state(&app_handle)
    {
        Ok(state) => state,
        Err(error) => {
            ai_state.set_selected_model(&target_identity.provenance(), false);
            return Err(error);
        }
    };
    ai_state.set_selected_model(&persisted_identity.provenance(), persisted_available);
    tracing::info!(model_id = model.id, "Local AI model selected");

    build_model_catalog_info(&app_handle, state.inner())
}

/** Returns one catalogue model's runtime identity and current availability. */
fn model_runtime_state(
    app_handle: &AppHandle,
    model: &'static ModelDescriptor,
) -> Result<(SelectedModelIdentity, bool), ModelManagerError> {
    let state = app_handle.state::<LocalModelState>();
    let info = build_model_info(app_handle, state.inner(), model)?;
    Ok((
        SelectedModelIdentity {
            model_id: model.id.to_string(),
            model_revision: model.source_revision.to_string(),
            model_sha256: model.sha256.to_string(),
            quantization: model.quantization.to_string(),
            model_path: PathBuf::from(info.model_path),
        },
        info.status == LocalModelStatus::Installed,
    ))
}

/** Returns the selected model's runtime identity and current availability. */
pub(crate) fn selected_model_runtime_state(
    app_handle: &AppHandle,
) -> Result<(SelectedModelIdentity, bool), ModelManagerError> {
    model_runtime_state(app_handle, selected_model(app_handle)?)
}

/** Resolves the complete identity of the currently selected installed model. */
pub(crate) fn installed_selected_model_identity(
    app_handle: &AppHandle,
) -> Result<SelectedModelIdentity, ModelManagerError> {
    let (identity, available) = selected_model_runtime_state(app_handle)?;
    if !available {
        return Err(ModelManagerError::new(
            "model_not_installed",
            "The local AI model is not installed",
        ));
    }

    Ok(identity)
}

/** Returns the default installation base directory for the local AI model. */
fn default_installation_base(app_handle: &AppHandle) -> Result<PathBuf, ModelManagerError> {
    app_handle
        .path()
        .app_local_data_dir()
        .map_err(|e| ModelManagerError::new("path_unavailable", e.to_string()))
}

/**
 * Returns the path to the location preference file for the local AI model installation,
 * which stores the user's preferred installation base directory for the model.
 */
fn location_preference_path(app_handle: &AppHandle) -> Result<PathBuf, ModelManagerError> {
    Ok(default_installation_base(app_handle)?
        .join("ai")
        .join(LOCATION_PREFERENCE_FILE_NAME))
}

/** Returns the complete default model preference without persisting it. */
fn default_model_preference(default_base: &Path) -> ModelPreference {
    ModelPreference {
        schema_version: LOCATION_PREFERENCE_SCHEMA_VERSION,
        base_directory: default_base.to_string_lossy().into_owned(),
        selected_model_id: default_model().id.to_string(),
    }
}

/** Returns the installation base directory for the local AI model. */
fn installation_base_directory(app_handle: &AppHandle) -> Result<PathBuf, ModelManagerError> {
    let preference = read_model_preference(
        &location_preference_path(app_handle)?,
        default_installation_base(app_handle)?,
    )?;

    Ok(PathBuf::from(preference.base_directory))
}

/** Returns the currently selected catalogue model. */
pub(crate) fn selected_model(
    app_handle: &AppHandle,
) -> Result<&'static ModelDescriptor, ModelManagerError> {
    let preference = read_model_preference(
        &location_preference_path(app_handle)?,
        default_installation_base(app_handle)?,
    )?;

    require_model(&preference.selected_model_id)
}

/** Returns the default model's identity. */
pub(crate) fn default_model_provenance() -> ModelProvenance {
    default_model().provenance()
}

/** Returns the persisted model preference, or the in-memory defaults if no file exists. */
fn read_model_preference(
    preference_path: &Path,
    default_base: PathBuf,
) -> Result<ModelPreference, ModelManagerError> {
    let content = match fs::read(preference_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(default_model_preference(&default_base));
        }
        Err(error) => {
            return Err(ModelManagerError::io(
                "Failed to read the model preference",
                error,
            ))
        }
    };

    let mut preference: ModelPreference = serde_json::from_slice(&content).map_err(|error| {
        ModelManagerError::new(
            "configuration_error",
            format!("The model preference is invalid: {error}"),
        )
    })?;

    let base_directory = PathBuf::from(preference.base_directory.trim());
    if preference.schema_version != LOCATION_PREFERENCE_SCHEMA_VERSION
        || !base_directory.is_absolute()
    {
        return Err(ModelManagerError::new(
            "configuration_error",
            "The model preference is invalid",
        ));
    }

    preference.base_directory = base_directory.to_string_lossy().into_owned();
    let selected_model_id = preference.selected_model_id.trim();
    if let Some(model) = model_by_id(selected_model_id) {
        preference.selected_model_id = model.id.to_string();
    } else {
        tracing::warn!(
            selected_model_id,
            fallback_model_id = default_model().id,
            "Persisted local AI model is no longer in the catalogue. Using the default model."
        );
        preference.selected_model_id = default_model().id.to_string();
    }

    Ok(preference)
}

/** Writes the complete model preference with an atomic same-directory replacement. */
fn write_model_preference(
    preference_path: &Path,
    preference: &ModelPreference,
) -> Result<(), ModelManagerError> {
    let base_directory = PathBuf::from(preference.base_directory.trim());
    if preference.schema_version != LOCATION_PREFERENCE_SCHEMA_VERSION
        || !base_directory.is_absolute()
        || model_by_id(preference.selected_model_id.trim()).is_none()
    {
        return Err(ModelManagerError::new(
            "configuration_error",
            "The model preference is invalid",
        ));
    }

    let serialized = serde_json::to_vec_pretty(&preference)
        .map_err(|error| ModelManagerError::new("configuration_error", error.to_string()))?;
    let parent = preference_path.parent().ok_or_else(|| {
        ModelManagerError::new(
            "path_unavailable",
            "The model location preference path has no parent directory",
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        ModelManagerError::io("Failed to create the model preference directory", error)
    })?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|error| {
        ModelManagerError::io("Failed to create the temporary model preference", error)
    })?;
    temporary.write_all(&serialized).map_err(|error| {
        ModelManagerError::io("Failed to save the temporary model preference", error)
    })?;
    temporary.as_file().sync_all().map_err(|error| {
        ModelManagerError::io("Failed to flush the temporary model preference", error)
    })?;
    temporary
        .persist(preference_path)
        .map_err(|error| ModelManagerError::io("Failed to replace the model preference", error))?;

    Ok(())
}

/** Reads, updates and atomically persists the complete model preference. */
fn update_model_preference(
    preference_path: &Path,
    default_base: PathBuf,
    update: impl FnOnce(&mut ModelPreference),
) -> Result<ModelPreference, ModelManagerError> {
    let mut preference = read_model_preference(preference_path, default_base)?;
    update(&mut preference);
    write_model_preference(preference_path, &preference)?;

    Ok(preference)
}

/** Validates the provided installation base directory for the local AI model. */
fn validate_installation_base(base_directory: &str) -> Result<PathBuf, ModelManagerError> {
    let trimmed = base_directory.trim();
    let path = PathBuf::from(trimmed);
    if trimmed.is_empty() || !path.is_absolute() || !path.is_dir() {
        return Err(ModelManagerError::new(
            "invalid_installation_location",
            "Select an existing absolute folder for the local model installation",
        ));
    }

    Ok(path)
}

/** Compares the two given paths whether they refer to the same directory or not. */
fn paths_refer_to_same_directory(first: &Path, second: &Path) -> bool {
    let normalized_first = first.canonicalize().unwrap_or_else(|_| first.to_path_buf());
    let normalized_second = second
        .canonicalize()
        .unwrap_or_else(|_| second.to_path_buf());

    // on Windows, compare paths case-insensitively, otherwise compare them directly
    if cfg!(windows) {
        normalized_first
            .to_string_lossy()
            .eq_ignore_ascii_case(&normalized_second.to_string_lossy())
    } else {
        normalized_first == normalized_second
    }
}

/** Returns one model's paths below the given installation base directory. */
fn model_paths_from_base(base_directory: &Path, model: &ModelDescriptor) -> ModelPaths {
    ModelPaths::from_directory(
        base_directory.join("ai").join("models").join(model.id),
        model,
    )
}

/** Returns one model's paths below the application's configured installation base. */
fn model_paths(
    app_handle: &AppHandle,
    model: &ModelDescriptor,
) -> Result<ModelPaths, ModelManagerError> {
    let base_directory = installation_base_directory(app_handle)?;

    Ok(model_paths_from_base(&base_directory, model))
}

fn metadata_from(path: &Path) -> Option<ArtifactMetadata> {
    fs::read(path)
        .ok()
        .and_then(|content| serde_json::from_slice(&content).ok())
}

fn file_size(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().map(|metadata| metadata.len())
}

fn inspect_files(paths: &ModelPaths, model: &ModelDescriptor) -> FileState {
    inspect_files_with_expected_size(paths, model, model.download_size)
}

/** Inspects the given model's files and returns their state. */
fn inspect_files_with_expected_size(
    paths: &ModelPaths,
    model: &ModelDescriptor,
    expected_size: u64,
) -> FileState {
    let installed_size = file_size(&paths.model);
    let partial_size = file_size(&paths.partial);
    let installed_metadata = metadata_from(&paths.install_metadata);
    let partial_metadata = metadata_from(&paths.partial_metadata);

    if let Some(size) = installed_size {
        let valid_metadata = installed_metadata
            .as_ref()
            .is_some_and(|metadata| metadata.matches_model(model));

        if size == expected_size && valid_metadata {
            return FileState {
                status: LocalModelStatus::Installed,
                installed_size_bytes: Some(size),
                downloaded_bytes: size,
                installed_at: installed_metadata.and_then(|metadata| metadata.installed_at),
            };
        }

        return FileState {
            status: LocalModelStatus::Corrupt,
            installed_size_bytes: Some(size),
            downloaded_bytes: partial_size.unwrap_or(0),
            installed_at: None,
        };
    }

    if let Some(size) = partial_size {
        let valid_metadata = partial_metadata
            .as_ref()
            .is_some_and(|metadata| metadata.matches_model(model));

        return FileState {
            status: if size <= expected_size && valid_metadata {
                LocalModelStatus::Partial
            } else {
                LocalModelStatus::Corrupt
            },
            installed_size_bytes: None,
            downloaded_bytes: size,
            installed_at: None,
        };
    }

    let has_orphaned_metadata = paths.install_metadata.exists()
        || paths.partial_metadata.exists()
        || paths.install_metadata_temporary.exists();

    FileState {
        status: if has_orphaned_metadata {
            LocalModelStatus::Corrupt
        } else {
            LocalModelStatus::NotInstalled
        },
        installed_size_bytes: None,
        downloaded_bytes: 0,
        installed_at: None,
    }
}

/** Returns whether any supported model has managed artifacts below the installation base. */
fn managed_model_files_present(base_directory: &Path) -> bool {
    model_catalog().iter().any(|model| {
        let paths = model_paths_from_base(base_directory, model);
        inspect_files(&paths, model).status != LocalModelStatus::NotInstalled
    })
}

fn available_space(path: &Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list();

    disks
        .list()
        .iter()
        .filter(|disk| path.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| disk.available_space())
}

fn active_operation(state: &LocalModelState) -> Option<Arc<InstallOperation>> {
    state
        .active_install
        .lock()
        .ok()
        .and_then(|operation| operation.clone())
}

/** Returns active installation progress only when it belongs to the provided model. */
fn active_progress_for_model(
    state: &LocalModelState,
    model: &ModelDescriptor,
) -> Option<OperationProgress> {
    active_operation(state)
        .filter(|operation| operation.matches_model(model))
        .map(|operation| operation.snapshot())
}

fn build_model_info(
    app_handle: &AppHandle,
    state: &LocalModelState,
    model: &'static ModelDescriptor,
) -> Result<LocalModelInfo, ModelManagerError> {
    let install_base_directory = installation_base_directory(app_handle)?;
    Ok(build_model_info_from_base(
        &install_base_directory,
        state,
        model,
    ))
}

/** Builds the local model information from the given installation base directory, local model state and model descriptor. */
fn build_model_info_from_base(
    install_base_directory: &Path,
    state: &LocalModelState,
    model: &'static ModelDescriptor,
) -> LocalModelInfo {
    let paths = model_paths_from_base(install_base_directory, model);
    let mut file_state = inspect_files(&paths, model);

    if let Some(progress) = active_progress_for_model(state, model) {
        file_state.status = progress.status;
        file_state.downloaded_bytes = progress.downloaded_bytes;
    }

    LocalModelInfo {
        model_id: model.id.to_string(),
        tier: model.tier,
        display_name: model.display_name.to_string(),
        creator: model.creator.to_string(),
        parameter_count: model.parameter_count.to_string(),
        format: model.format.to_string(),
        quantization: model.quantization.to_string(),
        license: model.license.to_string(),
        source_url: model.source_url.to_string(),
        artifact_url: model_artifact_url(model),
        license_url: model_license_url(model),
        source_revision: model.source_revision.to_string(),
        sha256: model.sha256.to_string(),
        expected_size_bytes: model.download_size,
        installed_size_bytes: file_state.installed_size_bytes,
        downloaded_bytes: file_state.downloaded_bytes,
        available_space_bytes: available_space(&paths.directory),
        install_directory: paths.directory.to_string_lossy().into_owned(),
        model_path: paths.model.to_string_lossy().into_owned(),
        installed_at: file_state.installed_at,
        status: file_state.status,
    }
}

/** Builds the local model catalog information containing the available models and the selected model preference. */
fn build_model_catalog_info(
    app_handle: &AppHandle,
    state: &LocalModelState,
) -> Result<LocalModelCatalogInfo, ModelManagerError> {
    let preference = read_model_preference(
        &location_preference_path(app_handle)?,
        default_installation_base(app_handle)?,
    )?;
    let install_base_directory = PathBuf::from(&preference.base_directory);
    let models = model_catalog()
        .iter()
        .map(|model| build_model_info_from_base(&install_base_directory, state, model))
        .collect();

    Ok(LocalModelCatalogInfo {
        selected_model_id: preference.selected_model_id,
        install_base_directory: preference.base_directory,
        models,
    })
}

/**
 * Removes the file at the given path if it exists.
 *
 * # Returns
 * Ok(()) if the file was successfully removed or did not exist,
 * or an error if the removal fails for any other reason than the file not being found.
 */
fn remove_file_if_present(path: &Path) -> Result<(), ModelManagerError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ModelManagerError::io(
            &format!("Failed to remove {}", path.display()),
            error,
        )),
    }
}

/**
 * Rejects the model directory if it is a symbolic link, as this could be unsafe.
 *
 * # Returns
 * Ok(()) if the model directory is not a symbolic link,
 * or an error if it is a symbolic link or if the inspection fails for any other reason.
 */
fn reject_symlinked_model_directory(paths: &ModelPaths) -> Result<(), ModelManagerError> {
    match fs::symlink_metadata(&paths.directory) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(ModelManagerError::new(
            "unsafe_model_directory",
            "The managed model directory cannot be a symbolic link",
        )),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ModelManagerError::io(
            "Failed to inspect the model directory",
            error,
        )),
    }
}
/**
 * Removes all managed artifacts associated with the model, including the model file,
 * partial downloads, metadata, and the model directory itself.
 *
 * # Returns
 * Ok(()) if all managed artifacts were successfully removed or did not exist,
 * or an error if the removal fails for any reason other than the files or directory not being found.
 */
fn remove_managed_artifacts(paths: &ModelPaths) -> Result<(), ModelManagerError> {
    reject_symlinked_model_directory(paths)?;

    for path in [
        &paths.model,
        &paths.partial,
        &paths.install_metadata,
        &paths.install_metadata_temporary,
        &paths.partial_metadata,
        &paths.license,
        &paths.notice,
    ] {
        remove_file_if_present(path)?;
    }

    match fs::remove_dir(&paths.directory) {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(ModelManagerError::io(
            "Failed to remove the model directory",
            error,
        )),
    }
}

/** Writes the given metadata to the specified path. */
fn write_metadata(path: &Path, metadata: &ArtifactMetadata) -> Result<(), ModelManagerError> {
    let serialized = serde_json::to_vec_pretty(metadata)
        .map_err(|e| ModelManagerError::new("metadata_error", e.to_string()))?;
    let mut file = fs::File::create(path)
        .map_err(|e| ModelManagerError::io("Failed to create model metadata", e))?;
    file.write_all(&serialized)
        .map_err(|e| ModelManagerError::io("Failed to write model metadata", e))?;
    file.sync_all()
        .map_err(|e| ModelManagerError::io("Failed to flush model metadata", e))
}

/**
 * Prepares the partial model file for download.
 * If the file is corrupt or invalid, it will be removed and recreated.
 *
 * # Returns
 * The current size of the partial model file.
 */
fn prepare_partial_file(
    paths: &ModelPaths,
    model: &ModelDescriptor,
) -> Result<u64, ModelManagerError> {
    let file_state = inspect_files(paths, model);

    if file_state.status == LocalModelStatus::Corrupt {
        remove_managed_artifacts(paths)?;
        fs::create_dir_all(&paths.directory)
            .map_err(|error| ModelManagerError::io("Failed to recreate model directory", error))?;
    }

    let current_size = file_size(&paths.partial).unwrap_or(0);
    let valid_partial_metadata = metadata_from(&paths.partial_metadata)
        .is_some_and(|metadata| metadata.matches_model(model));

    if current_size > model.download_size || (current_size > 0 && !valid_partial_metadata) {
        remove_file_if_present(&paths.partial)?;
        remove_file_if_present(&paths.partial_metadata)?;
    }

    if !paths.partial.exists() {
        fs::File::create(&paths.partial)
            .map_err(|error| ModelManagerError::io("Failed to create partial model file", error))?;
    }
    write_metadata(
        &paths.partial_metadata,
        &ArtifactMetadata::current(model, None),
    )?;

    Ok(file_size(&paths.partial).unwrap_or(0))
}

/**
 * Checks if there is enough free space for the model download.
 *
 * # Returns
 * Ok(()) if there is enough free space, otherwise an error indicating insufficient space.
*/
fn ensure_free_space(
    paths: &ModelPaths,
    model: &ModelDescriptor,
    downloaded_bytes: u64,
) -> Result<(), ModelManagerError> {
    let Some(free_space) = available_space(&paths.directory) else {
        return Ok(());
    };

    let required = model
        .download_size
        .saturating_sub(downloaded_bytes)
        .saturating_add(FREE_SPACE_SAFETY_MARGIN);

    if free_space < required {
        return Err(ModelManagerError::new(
            "insufficient_space",
            format!(
                "Not enough free space to install the model. At least {:.2} GB more is required.",
                (required - free_space) as f64 / 1000000000.0
            ),
        ));
    }

    Ok(())
}

/**
 * Returns a redirect policy that only allows HTTPS redirects and limits the number of redirects to 10.
 */
fn https_redirect_policy() -> Policy {
    Policy::custom(|attempt| {
        if attempt.url().scheme() != "https" {
            attempt.stop()
        } else if attempt.previous().len() >= 10 {
            attempt.error("too many redirects")
        } else {
            attempt.follow()
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DownloadWriteMode {
    Append,
    Restart,
}

/** Decides whether a download response can append to an existing partial artifact. */
fn download_write_mode(
    downloaded_bytes: u64,
    status: StatusCode,
    content_range: Option<&str>,
) -> Result<DownloadWriteMode, ModelManagerError> {
    if downloaded_bytes > 0 && status == StatusCode::PARTIAL_CONTENT {
        let expected_prefix = format!("bytes {downloaded_bytes}-");
        if !content_range.is_some_and(|value| value.starts_with(&expected_prefix)) {
            return Err(ModelManagerError::new(
                "invalid_resume_response",
                "The server returned an invalid resume range. Restarting the download...",
            ));
        }
        return Ok(DownloadWriteMode::Append);
    }

    if !status.is_success() {
        return Err(ModelManagerError::new(
            "download_failed",
            format!("The server returned HTTP {status}"),
        ));
    }

    Ok(DownloadWriteMode::Restart)
}

/**
 * Attempts to download the model, resuming if possible.
 *
 * # Returns
 * The number of bytes downloaded so far, or an error if the download failed or was cancelled.
 */
async fn download_attempt(
    client: &Client,
    model: &ModelDescriptor,
    paths: &ModelPaths,
    operation: &InstallOperation,
    on_event: &Channel<ModelInstallEvent>,
) -> Result<u64, ModelManagerError> {
    if operation.cancellation.is_cancelled() {
        return Err(ModelManagerError::cancelled());
    }

    let mut downloaded_bytes = file_size(&paths.partial).unwrap_or(0);
    if downloaded_bytes == model.download_size {
        return Ok(downloaded_bytes);
    }

    let mut request = client.get(model_download_url(model));
    if downloaded_bytes > 0 {
        request = request.header(RANGE, format!("bytes={downloaded_bytes}-"));
    }

    // send the request and wait for the response with cancellation support and error handling
    let response = tokio::select! {
        _ = operation.cancellation.cancelled() => return Err(ModelManagerError::cancelled()),
        response = request.send() => response.map_err(|e| {
            ModelManagerError::new("download_failed", format!("Model download failed: {e}"))
        })?,
    };

    let status = response.status();
    let content_range = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok());
    let write_mode = match download_write_mode(downloaded_bytes, status, content_range) {
        Ok(mode) => mode,
        Err(error) => {
            if error.code == "invalid_resume_response" {
                remove_file_if_present(&paths.partial)?;
            }
            return Err(error);
        }
    };
    let append = write_mode == DownloadWriteMode::Append;

    if write_mode == DownloadWriteMode::Restart && downloaded_bytes > 0 {
        downloaded_bytes = 0;
    }

    let mut file_options = tokio::fs::OpenOptions::new();
    file_options.create(true).write(true);

    if append {
        file_options.append(true);
    } else {
        file_options.truncate(true);
    }

    let mut file = file_options
        .open(&paths.partial)
        .await
        .map_err(|error| ModelManagerError::io("Failed to open partial model file", error))?;
    let mut stream = response.bytes_stream();
    let mut last_notification = Instant::now() - Duration::from_secs(1);

    operation.update(LocalModelStatus::Downloading, downloaded_bytes, on_event);

    loop {
        // wait for the next chunk of the response stream or cancellation
        let next_chunk = tokio::select! {
            _ = operation.cancellation.cancelled() => return Err(ModelManagerError::cancelled()),
            chunk = stream.next() => chunk,
        };

        let Some(chunk) = next_chunk else {
            break;
        };
        let chunk = chunk.map_err(|e| {
            ModelManagerError::new("download_failed", format!("Model download failed: {e}"))
        })?;

        file.write_all(&chunk)
            .await
            .map_err(|e| ModelManagerError::io("Failed to write model data", e))?;
        downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);

        if downloaded_bytes > model.download_size {
            return Err(ModelManagerError::new(
                "invalid_download_size",
                "The downloaded model is larger than expected",
            ));
        }

        // notify progress periodically or when the download completes
        if last_notification.elapsed() >= Duration::from_millis(250)
            || downloaded_bytes == model.download_size
        {
            operation.update(LocalModelStatus::Downloading, downloaded_bytes, on_event);
            last_notification = Instant::now();
        }
    }

    // flush and synchronize the file to ensure all data is written to disk
    file.flush()
        .await
        .map_err(|e| ModelManagerError::io("Failed to flush model data", e))?;
    file.sync_all()
        .await
        .map_err(|e| ModelManagerError::io("Failed to synchronize model data", e))?;

    if downloaded_bytes != model.download_size {
        return Err(ModelManagerError::new(
            "incomplete_download",
            format!(
                "The model download ended at {downloaded_bytes} of {} bytes",
                model.download_size
            ),
        ));
    }

    Ok(downloaded_bytes)
}

/**
 * Computes the SHA-256 hash of the file at the given path.
 * Returns the hash as a hexadecimal string.
 * If the operation is cancelled via the provided cancellation token, returns a cancelled error.
 */
fn sha256_file(path: &Path, cancellation: &CancellationToken) -> Result<String, ModelManagerError> {
    let mut file = fs::File::open(path)
        .map_err(|e| ModelManagerError::io("Failed to open model for verification", e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];

    loop {
        if cancellation.is_cancelled() {
            return Err(ModelManagerError::cancelled());
        }

        let read = file
            .read(&mut buffer)
            .map_err(|e| ModelManagerError::io("Failed to verify model", e))?;
        if read == 0 {
            break;
        }

        hasher.update(&buffer[..read]);
    }

    Ok(format!("{:x}", hasher.finalize()))
}

/** Verifies one downloaded artifact and removes only that model's partial files on mismatch. */
fn verify_downloaded_artifact(
    paths: &ModelPaths,
    model: &ModelDescriptor,
    cancellation: &CancellationToken,
) -> Result<(), ModelManagerError> {
    let checksum = sha256_file(&paths.partial, cancellation)?;
    if checksum.eq_ignore_ascii_case(model.sha256) {
        return Ok(());
    }

    remove_file_if_present(&paths.partial)?;
    remove_file_if_present(&paths.partial_metadata)?;
    Err(ModelManagerError::new(
        "checksum_mismatch",
        "The downloaded model failed its integrity check and was removed",
    ))
}

async fn install_model(
    model: &ModelDescriptor,
    paths: &ModelPaths,
    operation: &Arc<InstallOperation>,
    on_event: &Channel<ModelInstallEvent>,
) -> Result<(), ModelManagerError> {
    if !operation.matches_model(model) {
        return Err(ModelManagerError::new(
            "model_operation_mismatch",
            "The model installation operation does not match the requested model",
        ));
    }

    reject_symlinked_model_directory(paths)?;
    fs::create_dir_all(&paths.directory)
        .map_err(|e| ModelManagerError::io("Failed to create model directory", e))?;
    let downloaded_bytes = prepare_partial_file(paths, model)?;
    ensure_free_space(paths, model, downloaded_bytes)?;

    let client = Client::builder()
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION")
        ))
        .connect_timeout(Duration::from_secs(30))
        .redirect(https_redirect_policy())
        .build()
        .map_err(|e| ModelManagerError::new("http_client_error", e.to_string()))?;

    let mut last_error = None;
    for attempt in 0..MAX_DOWNLOAD_ATTEMPTS {
        match download_attempt(&client, model, paths, operation, on_event).await {
            Ok(_) => {
                last_error = None;
                break;
            }
            Err(error) if error.code == "cancelled" => return Err(error),
            Err(error) => {
                last_error = Some(error);
                if attempt + 1 < MAX_DOWNLOAD_ATTEMPTS {
                    if let Some(error) = last_error.as_ref() {
                        tracing::warn!(
                            model_id = model.id,
                            attempt = attempt + 1,
                            next_attempt = attempt + 2,
                            error_code = %error.code,
                            error = %error.message,
                            "Local AI model download attempt failed, retrying"
                        );
                    }

                    // wait for a backoff period before retrying the download
                    let wait = Duration::from_secs(1 << attempt);
                    tokio::select! {
                        _ = operation.cancellation.cancelled() => {
                            return Err(ModelManagerError::cancelled());
                        }
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
            }
        }
    }

    if let Some(error) = last_error {
        return Err(error);
    }

    operation.update(LocalModelStatus::Verifying, model.download_size, on_event);
    let verification_paths = paths.clone();
    let verification_model = *model;
    let cancellation = operation.cancellation.clone();
    tokio::task::spawn_blocking(move || {
        verify_downloaded_artifact(&verification_paths, &verification_model, &cancellation)
    })
    .await
    .map_err(|e| ModelManagerError::new("verification_failed", e.to_string()))??;

    let installed_metadata = ArtifactMetadata::current(model, Some(Utc::now().to_rfc3339()));
    write_metadata(&paths.install_metadata_temporary, &installed_metadata)?;
    fs::write(&paths.license, include_str!("../licenses/LICENSE-QWEN.txt"))
        .map_err(|e| ModelManagerError::io("Failed to write model license", e))?;
    fs::write(&paths.notice, model.notice_text)
        .map_err(|e| ModelManagerError::io("Failed to write model notice", e))?;

    remove_file_if_present(&paths.model)?;
    fs::rename(&paths.partial, &paths.model)
        .map_err(|e| ModelManagerError::io("Failed to activate downloaded model", e))?;
    fs::rename(&paths.install_metadata_temporary, &paths.install_metadata)
        .map_err(|e| ModelManagerError::io("Failed to activate model metadata", e))?;
    let _ = remove_file_if_present(&paths.partial_metadata);

    operation.update(LocalModelStatus::Installed, model.download_size, on_event);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::JoinHandle;
    use uuid::Uuid;

    /** Creates a new accepting channel for model install events. */
    fn accepting_channel() -> Channel<ModelInstallEvent> {
        Channel::new(|_| Ok(()))
    }

    /** Leaks a string value to a static lifetime. */
    fn leaked(value: impl Into<String>) -> &'static str {
        Box::leak(value.into().into_boxed_str())
    }

    /** Creates a new HTTP test model descriptor. */
    fn http_test_model(repository_url: String, download_size: u64) -> &'static ModelDescriptor {
        http_test_model_with_sha(repository_url, download_size, "unused".to_string())
    }

    /** Creates an HTTP test model descriptor with a verifiable artifact checksum. */
    fn http_test_model_with_sha(
        repository_url: String,
        download_size: u64,
        sha256: String,
    ) -> &'static ModelDescriptor {
        Box::leak(Box::new(ModelDescriptor {
            id: leaked(format!("http-test-{}", Uuid::new_v4())),
            display_name: "HTTP Test Model",
            creator: "test",
            parameter_count: "tiny",
            tier: ModelTier::Lightweight,
            format: "GGUF",
            quantization: "test",
            license: "test",
            file_name: "model test.gguf",
            download_size,
            sha256: leaked(sha256),
            source_revision: "revision",
            source_url: "http://127.0.0.1",
            repository_url: leaked(repository_url),
            notice_text: "test",
        }))
    }

    /** A simple HTTP test server for serving model files. */
    struct HttpTestServer {
        repository_url: String,
        request: Arc<Mutex<String>>,
        request_count: Arc<AtomicUsize>,
        thread: Option<JoinHandle<()>>,
    }

    impl HttpTestServer {
        /** Starts a new HTTP test server with the given response status, headers and chunks. */
        fn start(
            status: &str,
            extra_headers: &[(&str, String)],
            chunks: Vec<(Vec<u8>, Duration)>,
        ) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let request = Arc::new(Mutex::new(String::new()));
            let captured_request = Arc::clone(&request);
            let request_count = Arc::new(AtomicUsize::new(0));
            let captured_count = Arc::clone(&request_count);
            let status = status.to_string();
            let headers = extra_headers
                .iter()
                .map(|(name, value)| ((*name).to_string(), value.clone()))
                .collect::<Vec<_>>();
            let content_length: usize = chunks.iter().map(|(chunk, _)| chunk.len()).sum();
            let thread = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut bytes = Vec::new();
                let mut buffer = [0_u8; 1024];
                while !bytes.windows(4).any(|window| window == b"\r\n\r\n") {
                    let read = stream.read(&mut buffer).unwrap();
                    if read == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buffer[..read]);
                }
                *captured_request.lock().unwrap() = String::from_utf8_lossy(&bytes).into_owned();
                captured_count.fetch_add(1, Ordering::SeqCst);

                let mut response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {content_length}\r\nConnection: close\r\n"
                );
                for (name, value) in headers {
                    response.push_str(&format!("{name}: {value}\r\n"));
                }
                response.push_str("\r\n");
                stream.write_all(response.as_bytes()).unwrap();
                stream.flush().unwrap();
                for (chunk, delay) in chunks {
                    if !delay.is_zero() {
                        std::thread::sleep(delay);
                    }
                    if stream.write_all(&chunk).is_err() {
                        break;
                    }
                    let _ = stream.flush();
                }
            });

            Self {
                repository_url: format!("http://{address}"),
                request,
                request_count,
                thread: Some(thread),
            }
        }

        /** Starts a server that returns the same empty error response repeatedly. */
        fn start_repeated_error(status: &str, response_count: usize) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let request = Arc::new(Mutex::new(String::new()));
            let captured_request = Arc::clone(&request);
            let request_count = Arc::new(AtomicUsize::new(0));
            let captured_count = Arc::clone(&request_count);
            let status = status.to_string();
            let thread = std::thread::spawn(move || {
                for _ in 0..response_count {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut bytes = Vec::new();
                    let mut buffer = [0_u8; 1024];
                    while !bytes.windows(4).any(|window| window == b"\r\n\r\n") {
                        let read = stream.read(&mut buffer).unwrap();
                        if read == 0 {
                            break;
                        }
                        bytes.extend_from_slice(&buffer[..read]);
                    }
                    *captured_request.lock().unwrap() =
                        String::from_utf8_lossy(&bytes).into_owned();
                    captured_count.fetch_add(1, Ordering::SeqCst);
                    write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                }
            });

            Self {
                repository_url: format!("http://{address}"),
                request,
                request_count,
                thread: Some(thread),
            }
        }

        /** Returns the captured HTTP request as a string. */
        fn request(&self) -> String {
            self.request.lock().unwrap().clone()
        }

        /** Returns the number of captured HTTP requests. */
        fn request_count(&self) -> usize {
            self.request_count.load(Ordering::SeqCst)
        }
    }

    impl Drop for HttpTestServer {
        /** Cleans up the HTTP test server. */
        fn drop(&mut self) {
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap();
            }
        }
    }

    /** Generates temporary model paths. */
    fn temporary_paths() -> ModelPaths {
        temporary_paths_for(default_model())
    }

    /** Generates temporary paths for the provided model. */
    fn temporary_paths_for(model: &ModelDescriptor) -> ModelPaths {
        ModelPaths::from_directory(
            std::env::temp_dir().join(format!("sim-telemetry-model-test-{}", Uuid::new_v4())),
            model,
        )
    }

    /** Creates a file of the specified size at the given path. */
    fn create_sized_file(path: &Path, size: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = fs::File::create(path).unwrap();
        file.set_len(size).unwrap();
    }

    #[test]
    fn catalogue_contains_the_three_ordered_qwen_sizes_and_balanced_default() {
        let models = model_catalog();

        assert_eq!(models.len(), 3);
        assert_eq!(models[0].id, "qwen3.5-2b-q4-k-m");
        assert_eq!(models[0].tier, ModelTier::Lightweight);
        assert_eq!(models[1].id, DEFAULT_MODEL_ID);
        assert_eq!(models[1].tier, ModelTier::Balanced);
        assert_eq!(models[2].id, "qwen3.5-9b-q4-k-m");
        assert_eq!(models[2].tier, ModelTier::Large);
        assert_eq!(default_model(), &models[1]);
        assert!(model_by_id("unsupported-model").is_none());
    }

    #[test]
    fn catalogue_entries_have_unique_safe_ids_files_and_pinned_artifacts() {
        let mut ids = HashSet::new();
        let mut files = HashSet::new();

        for model in model_catalog() {
            assert!(ids.insert(model.id));
            assert!(files.insert(model.file_name));
            assert!(model.id.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || matches!(character, '-' | '.')
            }));
            assert!(model.file_name.ends_with(".gguf"));
            assert!(model.download_size > 0);
            assert_eq!(model.format, "GGUF");
            assert_eq!(model.quantization, "Q4_K_M");
            assert_eq!(model.license, "Apache-2.0");
            assert_eq!(model.sha256.len(), 64);
            assert!(model
                .sha256
                .chars()
                .all(|character| character.is_ascii_hexdigit() && !character.is_ascii_uppercase()));
            assert_eq!(model.source_revision.len(), 40);
            assert!(model
                .source_revision
                .chars()
                .all(|character| character.is_ascii_hexdigit() && !character.is_ascii_uppercase()));
            assert!(model.source_url.starts_with("https://huggingface.co/Qwen/"));
            assert!(model
                .repository_url
                .starts_with("https://huggingface.co/lmstudio-community/"));
            assert!(model.notice_text.contains(model.display_name));
            assert!(model.notice_text.contains(model.file_name));
            assert!(model.notice_text.contains(model.source_revision));
            assert!(model.notice_text.contains(model.sha256));

            let download_url = model_download_url(model);
            assert!(download_url.contains(model.source_revision));
            assert!(download_url.ends_with(model.file_name));
            assert!(!download_url.contains("/main/"));
        }
    }

    #[test]
    fn default_descriptor_preserves_existing_qwen_4b_install_metadata() {
        let model = default_model();

        assert_eq!(model.id, "qwen3.5-4b-q4-k-m");
        assert_eq!(model.display_name, "Qwen3.5-4B");
        assert_eq!(model.creator, "Qwen / Alibaba Cloud");
        assert_eq!(model.parameter_count, "4B");
        assert_eq!(model.tier, ModelTier::Balanced);
        assert_eq!(model.format, "GGUF");
        assert_eq!(model.quantization, "Q4_K_M");
        assert_eq!(model.license, "Apache-2.0");
        assert_eq!(model.file_name, "Qwen3.5-4B-Q4_K_M.gguf");
        assert_eq!(model.download_size, 2_707_513_696);
        assert_eq!(
            model.sha256,
            "25082a7dd3776cc3c741c6347d3bd04523f05796607b3fbc32fa3a25dfa1418c"
        );
        assert_eq!(
            model.source_revision,
            "f9f88ac3e234be915e23811a6d28ea287bdb927e"
        );
        assert_eq!(model.source_url, "https://huggingface.co/Qwen/Qwen3.5-4B");
        assert_eq!(
            model.repository_url,
            "https://huggingface.co/lmstudio-community/Qwen3.5-4B-GGUF"
        );
        assert_eq!(default_model_provenance(), model.provenance());
        assert_eq!(
            model_download_url(model),
            "https://huggingface.co/lmstudio-community/Qwen3.5-4B-GGUF/resolve/f9f88ac3e234be915e23811a6d28ea287bdb927e/Qwen3.5-4B-Q4_K_M.gguf"
        );
        assert_eq!(
            model_artifact_url(model),
            "https://huggingface.co/lmstudio-community/Qwen3.5-4B-GGUF/blob/f9f88ac3e234be915e23811a6d28ea287bdb927e/Qwen3.5-4B-Q4_K_M.gguf"
        );
        assert_eq!(
            model_license_url(model),
            "https://huggingface.co/Qwen/Qwen3.5-4B/blob/main/LICENSE"
        );

        let metadata = ArtifactMetadata::current(model, None);
        assert_eq!(metadata.schema_version, INSTALL_METADATA_SCHEMA_VERSION);
        assert_eq!(metadata.model_id, model.id);
        assert_eq!(metadata.source_revision, model.source_revision);
        assert_eq!(metadata.file_name, model.file_name);
        assert_eq!(metadata.expected_size_bytes, model.download_size);
        assert_eq!(metadata.sha256, model.sha256);
        assert!(metadata.installed_at.is_none());
        assert!(metadata.matches_model(model));

        let notice = model.notice_text;
        assert!(notice.contains(model.display_name));
        assert!(notice.contains(model.file_name));
        assert!(notice.contains(model.source_revision));
        assert!(notice.contains(model.sha256));
    }

    #[test]
    fn catalogue_models_have_isolated_directories_and_artifact_names() {
        let base = std::env::temp_dir().join(format!(
            "sim-telemetry-model-catalogue-paths-test-{}",
            Uuid::new_v4()
        ));
        let mut directories = HashSet::new();
        let mut artifacts = HashSet::new();

        for model in model_catalog() {
            let paths = model_paths_from_base(&base, model);
            assert_eq!(
                paths.directory,
                base.join("ai").join("models").join(model.id)
            );
            assert_eq!(paths.model, paths.directory.join(model.file_name));
            assert_eq!(
                paths.partial,
                paths.directory.join(format!("{}.part", model.file_name))
            );
            assert!(directories.insert(paths.directory));
            assert!(artifacts.insert(paths.model));
        }
    }

    #[test]
    fn command_model_ids_require_an_exact_catalogue_match() {
        assert_eq!(
            require_model("qwen3.5-2b-q4-k-m").unwrap().tier,
            ModelTier::Lightweight
        );
        for invalid in [
            "",
            " qwen3.5-2b-q4-k-m",
            "qwen3.5-2b-q4-k-m ",
            "QWEN3.5-2B-Q4-K-M",
            "../qwen3.5-2b-q4-k-m",
        ] {
            assert_eq!(require_model(invalid).unwrap_err().code, "invalid_model_id");
        }
    }

    #[test]
    fn artifact_metadata_and_progress_are_scoped_to_one_model() {
        let lightweight = model_by_id("qwen3.5-2b-q4-k-m").unwrap();
        let balanced = default_model();
        let metadata = ArtifactMetadata::current(lightweight, None);

        assert!(metadata.matches_model(lightweight));
        assert!(!metadata.matches_model(balanced));

        let state = LocalModelState::default();
        let operation = Arc::new(InstallOperation::new(lightweight, 128));
        *state.active_install.lock().unwrap() = Some(operation);

        assert_eq!(
            active_progress_for_model(&state, lightweight)
                .unwrap()
                .downloaded_bytes,
            128
        );
        assert!(active_progress_for_model(&state, balanced).is_none());
    }

    #[test]
    fn inspecting_and_removing_one_model_preserves_other_model_artifacts() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-isolation-test-{}",
            Uuid::new_v4()
        ));
        let lightweight = model_by_id("qwen3.5-2b-q4-k-m").unwrap();
        let balanced = default_model();
        let lightweight_paths = model_paths_from_base(&root, lightweight);
        let balanced_paths = model_paths_from_base(&root, balanced);
        let test_size = 256;

        create_sized_file(&lightweight_paths.model, test_size);
        write_metadata(
            &lightweight_paths.install_metadata,
            &ArtifactMetadata::current(lightweight, None),
        )
        .unwrap();
        create_sized_file(&balanced_paths.model, test_size);
        write_metadata(
            &balanced_paths.install_metadata,
            &ArtifactMetadata::current(balanced, None),
        )
        .unwrap();

        assert_eq!(
            inspect_files_with_expected_size(&lightweight_paths, lightweight, test_size).status,
            LocalModelStatus::Installed
        );
        assert_eq!(
            inspect_files_with_expected_size(&balanced_paths, balanced, test_size).status,
            LocalModelStatus::Installed
        );
        assert!(managed_model_files_present(&root));

        remove_managed_artifacts(&lightweight_paths).unwrap();

        assert!(!lightweight_paths.directory.exists());
        assert!(balanced_paths.model.exists());
        assert_eq!(
            inspect_files_with_expected_size(&balanced_paths, balanced, test_size).status,
            LocalModelStatus::Installed
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_model_paths_below_the_selected_base() {
        let base = std::env::temp_dir().join("sim-telemetry-model-base");
        let paths = model_paths_from_base(&base, default_model());

        assert_eq!(
            paths.directory,
            base.join("ai").join("models").join(default_model().id)
        );
        assert_eq!(paths.model, paths.directory.join(default_model().file_name));
    }

    #[test]
    fn missing_model_preference_uses_defaults_without_writing_a_file() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-preference-default-test-{}",
            Uuid::new_v4()
        ));
        let default_base = root.join("default");
        let preference_path = root.join("config").join(LOCATION_PREFERENCE_FILE_NAME);

        let preference = read_model_preference(&preference_path, default_base.clone()).unwrap();

        assert_eq!(preference.schema_version, 1);
        assert_eq!(PathBuf::from(preference.base_directory), default_base);
        assert_eq!(preference.selected_model_id, default_model().id);
        assert!(!preference_path.exists());
    }

    #[test]
    fn model_preferences_round_trip_every_catalogue_selection_and_replace_atomically() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-preference-round-trip-test-{}",
            Uuid::new_v4()
        ));
        let base_directory = root.join("models");
        let preference_path = root.join("config").join(LOCATION_PREFERENCE_FILE_NAME);

        for model in model_catalog() {
            let expected = ModelPreference {
                schema_version: LOCATION_PREFERENCE_SCHEMA_VERSION,
                base_directory: base_directory.to_string_lossy().into_owned(),
                selected_model_id: model.id.to_string(),
            };
            write_model_preference(&preference_path, &expected).unwrap();

            assert_eq!(
                read_model_preference(&preference_path, PathBuf::new()).unwrap(),
                expected
            );
        }

        assert_eq!(fs::read_dir(root.join("config")).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn updating_one_model_preference_field_preserves_the_other() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-preference-update-test-{}",
            Uuid::new_v4()
        ));
        let default_base = root.join("default");
        let first_base = root.join("first");
        let second_base = root.join("second");
        let preference_path = root.join("config").join(LOCATION_PREFERENCE_FILE_NAME);
        let lightweight = model_by_id("qwen3.5-2b-q4-k-m").unwrap();
        let large = model_by_id("qwen3.5-9b-q4-k-m").unwrap();
        write_model_preference(
            &preference_path,
            &ModelPreference {
                schema_version: LOCATION_PREFERENCE_SCHEMA_VERSION,
                base_directory: first_base.to_string_lossy().into_owned(),
                selected_model_id: lightweight.id.to_string(),
            },
        )
        .unwrap();

        let location_update =
            update_model_preference(&preference_path, default_base.clone(), |preference| {
                preference.base_directory = second_base.to_string_lossy().into_owned();
            })
            .unwrap();
        assert_eq!(location_update.selected_model_id, lightweight.id);
        assert_eq!(PathBuf::from(&location_update.base_directory), second_base);

        let selection_update =
            update_model_preference(&preference_path, default_base, |preference| {
                preference.selected_model_id = large.id.to_string();
            })
            .unwrap();
        assert_eq!(selection_update.selected_model_id, large.id);
        assert_eq!(PathBuf::from(selection_update.base_directory), second_base);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unknown_persisted_model_falls_back_to_4b_and_preserves_the_base() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-preference-fallback-test-{}",
            Uuid::new_v4()
        ));
        let selected_base = root.join("selected");
        let preference_path = root.join("config").join(LOCATION_PREFERENCE_FILE_NAME);
        fs::create_dir_all(preference_path.parent().unwrap()).unwrap();
        fs::write(
            &preference_path,
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema_version": 1,
                "base_directory": selected_base,
                "selected_model_id": "removed-from-catalogue"
            }))
            .unwrap(),
        )
        .unwrap();

        let preference = read_model_preference(&preference_path, root.join("default")).unwrap();
        assert_eq!(preference.selected_model_id, default_model().id);
        assert_eq!(PathBuf::from(preference.base_directory), selected_base);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn invalid_model_preferences_and_installation_locations_are_rejected() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-preference-invalid-test-{}",
            Uuid::new_v4()
        ));
        let preference_path = root.join("config").join(LOCATION_PREFERENCE_FILE_NAME);
        fs::create_dir_all(preference_path.parent().unwrap()).unwrap();

        fs::write(&preference_path, b"not json").unwrap();
        assert_eq!(
            read_model_preference(&preference_path, root.join("default"))
                .unwrap_err()
                .code,
            "configuration_error"
        );

        for invalid in [
            serde_json::json!({
                "schema_version": 1,
                "base_directory": root.join("models")
            }),
            serde_json::json!({
                "schema_version": 2,
                "base_directory": root.join("models"),
                "selected_model_id": default_model().id
            }),
            serde_json::json!({
                "schema_version": 1,
                "base_directory": "relative-folder",
                "selected_model_id": default_model().id
            }),
        ] {
            fs::write(
                &preference_path,
                serde_json::to_vec_pretty(&invalid).unwrap(),
            )
            .unwrap();
            assert_eq!(
                read_model_preference(&preference_path, root.join("default"))
                    .unwrap_err()
                    .code,
                "configuration_error"
            );
        }

        let invalid_selection = ModelPreference {
            schema_version: 1,
            base_directory: root.join("models").to_string_lossy().into_owned(),
            selected_model_id: "not-in-the-catalogue".to_string(),
        };
        assert_eq!(
            write_model_preference(&preference_path, &invalid_selection)
                .unwrap_err()
                .code,
            "configuration_error"
        );
        assert_eq!(
            validate_installation_base("relative-folder")
                .unwrap_err()
                .code,
            "invalid_installation_location"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_interrupted_temporary_write_cannot_replace_the_valid_preference() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-preference-interruption-test-{}",
            Uuid::new_v4()
        ));
        let preference_directory = root.join("config");
        let preference_path = preference_directory.join(LOCATION_PREFERENCE_FILE_NAME);
        let original = ModelPreference {
            schema_version: 1,
            base_directory: root.join("original").to_string_lossy().into_owned(),
            selected_model_id: default_model().id.to_string(),
        };
        write_model_preference(&preference_path, &original).unwrap();

        let replacement = ModelPreference {
            schema_version: 1,
            base_directory: root.join("replacement").to_string_lossy().into_owned(),
            selected_model_id: "qwen3.5-9b-q4-k-m".to_string(),
        };
        let mut interrupted = tempfile::NamedTempFile::new_in(&preference_directory).unwrap();
        interrupted
            .write_all(&serde_json::to_vec_pretty(&replacement).unwrap())
            .unwrap();
        interrupted.as_file().sync_all().unwrap();

        assert_eq!(
            read_model_preference(&preference_path, root.join("default")).unwrap(),
            original
        );
        drop(interrupted);
        assert_eq!(
            read_model_preference(&preference_path, root.join("default")).unwrap(),
            original
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inspects_absent_partial_installed_and_corrupt_artifacts() {
        let paths = temporary_paths();
        let expected_size = 256;
        assert_eq!(
            inspect_files_with_expected_size(&paths, default_model(), expected_size).status,
            LocalModelStatus::NotInstalled
        );

        create_sized_file(&paths.partial, 128);
        write_metadata(
            &paths.partial_metadata,
            &ArtifactMetadata::current(default_model(), None),
        )
        .unwrap();

        let partial = inspect_files_with_expected_size(&paths, default_model(), expected_size);
        assert_eq!(partial.status, LocalModelStatus::Partial);
        assert_eq!(partial.downloaded_bytes, 128);

        remove_file_if_present(&paths.partial).unwrap();
        remove_file_if_present(&paths.partial_metadata).unwrap();
        create_sized_file(&paths.model, expected_size);
        write_metadata(
            &paths.install_metadata,
            &ArtifactMetadata::current(default_model(), Some("2026-10-25T12:00:00Z".to_string())),
        )
        .unwrap();

        let installed = inspect_files_with_expected_size(&paths, default_model(), expected_size);
        assert_eq!(installed.status, LocalModelStatus::Installed);
        assert_eq!(
            installed.installed_at.as_deref(),
            Some("2026-10-25T12:00:00Z")
        );

        fs::OpenOptions::new()
            .write(true)
            .open(&paths.model)
            .unwrap()
            .set_len(42)
            .unwrap();
        assert_eq!(
            inspect_files_with_expected_size(&paths, default_model(), expected_size).status,
            LocalModelStatus::Corrupt
        );

        remove_managed_artifacts(&paths).unwrap();
        assert!(!paths.directory.exists());
    }

    #[test]
    fn stale_partial_metadata_is_discarded_before_installation() {
        let paths = temporary_paths();
        create_sized_file(&paths.partial, 128);
        let mut stale = ArtifactMetadata::current(default_model(), None);
        stale.source_revision = "old-revision".to_string();
        write_metadata(&paths.partial_metadata, &stale).unwrap();

        assert_eq!(prepare_partial_file(&paths, default_model()).unwrap(), 0);
        assert_eq!(file_size(&paths.partial), Some(0));
        assert!(metadata_from(&paths.partial_metadata)
            .unwrap()
            .matches_model(default_model()));

        remove_managed_artifacts(&paths).unwrap();
    }

    #[test]
    fn valid_partial_downloads_are_retained_independently_for_every_catalogue_model() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-resume-test-{}",
            Uuid::new_v4()
        ));
        let paths = model_catalog()
            .iter()
            .map(|model| model_paths_from_base(&root, model))
            .collect::<Vec<_>>();

        for (model, model_paths) in model_catalog().iter().zip(&paths) {
            create_sized_file(&model_paths.partial, 128);
            write_metadata(
                &model_paths.partial_metadata,
                &ArtifactMetadata::current(model, None),
            )
            .unwrap();
        }

        for (model, model_paths) in model_catalog().iter().zip(&paths) {
            assert_eq!(prepare_partial_file(model_paths, model).unwrap(), 128);
            for (other_model, other_paths) in model_catalog().iter().zip(&paths) {
                assert_eq!(file_size(&other_paths.partial), Some(128));
                assert!(metadata_from(&other_paths.partial_metadata)
                    .unwrap()
                    .matches_model(other_model));
            }
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn download_response_handling_appends_only_a_matching_partial_range() {
        assert_eq!(
            download_write_mode(128, StatusCode::PARTIAL_CONTENT, Some("bytes 128-255/256"))
                .unwrap(),
            DownloadWriteMode::Append
        );
        assert_eq!(
            download_write_mode(128, StatusCode::OK, None).unwrap(),
            DownloadWriteMode::Restart
        );
        assert_eq!(
            download_write_mode(0, StatusCode::PARTIAL_CONTENT, None).unwrap(),
            DownloadWriteMode::Restart
        );
        assert_eq!(
            download_write_mode(128, StatusCode::PARTIAL_CONTENT, Some("bytes 64-255/256"))
                .unwrap_err()
                .code,
            "invalid_resume_response"
        );
        assert_eq!(
            download_write_mode(128, StatusCode::RANGE_NOT_SATISFIABLE, None)
                .unwrap_err()
                .code,
            "download_failed"
        );
    }

    #[test]
    fn removal_preserves_unmanaged_files_in_the_model_directory() {
        let paths = temporary_paths();
        fs::create_dir_all(&paths.directory).unwrap();
        fs::write(&paths.partial, b"partial model").unwrap();
        fs::write(&paths.notice, b"model notice").unwrap();
        let unmanaged = paths.directory.join("user-note.txt");
        fs::write(&unmanaged, b"keep me").unwrap();

        remove_managed_artifacts(&paths).unwrap();

        assert!(!paths.partial.exists());
        assert!(!paths.notice.exists());
        assert!(unmanaged.exists());
        fs::remove_file(unmanaged).unwrap();
        fs::remove_dir(paths.directory).unwrap();
    }

    #[test]
    fn verifies_sha256_and_honors_cancellation() {
        let paths = temporary_paths();
        fs::create_dir_all(&paths.directory).unwrap();
        fs::write(&paths.partial, b"sim telemetry").unwrap();
        let cancellation = CancellationToken::new();

        assert_eq!(
            sha256_file(&paths.partial, &cancellation).unwrap(),
            "81c0b5461b2d60505b9738633ec2331f2d80ec14977933ac24cdf04cc5e9c2d1"
        );

        cancellation.cancel();
        assert_eq!(
            sha256_file(&paths.partial, &cancellation).unwrap_err().code,
            "cancelled"
        );

        remove_managed_artifacts(&paths).unwrap();
    }

    #[test]
    fn checksum_failure_removes_only_the_failed_models_partial_artifacts() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-checksum-isolation-test-{}",
            Uuid::new_v4()
        ));
        let failed_model = default_model();
        let preserved_model = model_by_id("qwen3.5-2b-q4-k-m").unwrap();
        let failed_paths = model_paths_from_base(&root, failed_model);
        let preserved_paths = model_paths_from_base(&root, preserved_model);

        fs::create_dir_all(&failed_paths.directory).unwrap();
        fs::write(&failed_paths.partial, b"corrupt model").unwrap();
        write_metadata(
            &failed_paths.partial_metadata,
            &ArtifactMetadata::current(failed_model, None),
        )
        .unwrap();
        fs::create_dir_all(&preserved_paths.directory).unwrap();
        fs::write(&preserved_paths.partial, b"other partial model").unwrap();
        write_metadata(
            &preserved_paths.partial_metadata,
            &ArtifactMetadata::current(preserved_model, None),
        )
        .unwrap();

        let error =
            verify_downloaded_artifact(&failed_paths, failed_model, &CancellationToken::new())
                .unwrap_err();

        assert_eq!(error.code, "checksum_mismatch");
        assert!(!failed_paths.partial.exists());
        assert!(!failed_paths.partial_metadata.exists());
        assert_eq!(
            fs::read(&preserved_paths.partial).unwrap(),
            b"other partial model"
        );
        assert!(metadata_from(&preserved_paths.partial_metadata)
            .unwrap()
            .matches_model(preserved_model));

        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn uninstalling_a_non_selected_model_does_not_touch_the_selected_runtime_or_files() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-non-selected-uninstall-test-{}",
            Uuid::new_v4()
        ));
        let target = model_by_id("qwen3.5-2b-q4-k-m").unwrap();
        let selected = default_model();
        let target_paths = model_paths_from_base(&root, target);
        let selected_paths = model_paths_from_base(&root, selected);
        fs::create_dir_all(&target_paths.directory).unwrap();
        fs::write(&target_paths.partial, b"remove me").unwrap();
        fs::create_dir_all(&selected_paths.directory).unwrap();
        fs::write(&selected_paths.model, b"keep me").unwrap();

        let unload_calls = Arc::new(AtomicUsize::new(0));
        let unload_calls_for_callback = Arc::clone(&unload_calls);
        let availability_updates = Arc::new(Mutex::new(Vec::new()));
        let updates_for_callback = Arc::clone(&availability_updates);
        uninstall_model_at_paths(
            &target_paths,
            false,
            move || {
                unload_calls_for_callback.fetch_add(1, Ordering::SeqCst);
                std::future::ready(Ok(()))
            },
            || -> Result<bool, ModelManagerError> {
                panic!("non-selected uninstall must not inspect selected runtime availability")
            },
            move |available| updates_for_callback.lock().unwrap().push(available),
        )
        .await
        .unwrap();

        assert_eq!(unload_calls.load(Ordering::SeqCst), 0);
        assert!(availability_updates.lock().unwrap().is_empty());
        assert!(!target_paths.partial.exists());
        assert_eq!(fs::read(&selected_paths.model).unwrap(), b"keep me");

        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn uninstalling_the_selected_idle_model_unloads_then_marks_it_unavailable() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-selected-uninstall-test-{}",
            Uuid::new_v4()
        ));
        let paths = model_paths_from_base(&root, default_model());
        let preference_path = root.join("config").join(LOCATION_PREFERENCE_FILE_NAME);
        let preference = ModelPreference {
            schema_version: LOCATION_PREFERENCE_SCHEMA_VERSION,
            base_directory: root.to_string_lossy().into_owned(),
            selected_model_id: default_model().id.to_string(),
        };
        write_model_preference(&preference_path, &preference).unwrap();
        fs::create_dir_all(&paths.directory).unwrap();
        fs::write(&paths.partial, b"remove me").unwrap();
        let unload_calls = Arc::new(AtomicUsize::new(0));
        let unload_calls_for_callback = Arc::clone(&unload_calls);
        let availability_updates = Arc::new(Mutex::new(Vec::new()));
        let updates_for_callback = Arc::clone(&availability_updates);

        uninstall_model_at_paths(
            &paths,
            true,
            move || {
                unload_calls_for_callback.fetch_add(1, Ordering::SeqCst);
                std::future::ready(Ok(()))
            },
            || -> Result<bool, ModelManagerError> {
                panic!("successful removal must not re-resolve runtime availability")
            },
            move |available| updates_for_callback.lock().unwrap().push(available),
        )
        .await
        .unwrap();

        assert_eq!(unload_calls.load(Ordering::SeqCst), 1);
        assert_eq!(*availability_updates.lock().unwrap(), [false]);
        assert!(!paths.partial.exists());
        assert!(!paths.directory.exists());
        assert_eq!(
            read_model_preference(&preference_path, root.join("default")).unwrap(),
            preference
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn uninstalling_the_selected_busy_model_preserves_files_and_runtime_state() {
        let paths = temporary_paths();
        fs::create_dir_all(&paths.directory).unwrap();
        fs::write(&paths.partial, b"keep me").unwrap();
        let availability_updates = Arc::new(Mutex::new(Vec::new()));
        let updates_for_callback = Arc::clone(&availability_updates);

        let error = uninstall_model_at_paths(
            &paths,
            true,
            || {
                std::future::ready(Err(ModelManagerError::new(
                    "runtime_busy",
                    "The runtime is busy",
                )))
            },
            || -> Result<bool, ModelManagerError> {
                panic!("failed unload must not re-resolve runtime availability")
            },
            move |available| updates_for_callback.lock().unwrap().push(available),
        )
        .await
        .unwrap_err();

        assert_eq!(error.code, "runtime_busy");
        assert_eq!(fs::read(&paths.partial).unwrap(), b"keep me");
        assert!(availability_updates.lock().unwrap().is_empty());

        fs::remove_dir_all(paths.directory).unwrap();
    }

    #[tokio::test]
    async fn selected_uninstall_refreshes_availability_when_removal_fails() {
        let paths = temporary_paths();
        fs::create_dir_all(&paths.model).unwrap();
        let availability_updates = Arc::new(Mutex::new(Vec::new()));
        let updates_for_callback = Arc::clone(&availability_updates);

        let error = uninstall_model_at_paths(
            &paths,
            true,
            || std::future::ready(Ok(())),
            || Ok(true),
            move |available| updates_for_callback.lock().unwrap().push(available),
        )
        .await
        .unwrap_err();

        assert_eq!(error.code, "filesystem_error");
        assert_eq!(*availability_updates.lock().unwrap(), [true]);
        assert!(paths.model.is_dir());

        fs::remove_dir_all(paths.directory).unwrap();
    }

    #[tokio::test]
    async fn model_download_http_boundary_handles_fresh_and_resumed_downloads() {
        let fresh_bytes = b"complete model".to_vec();
        let fresh_server = HttpTestServer::start(
            "200 OK",
            &[("Content-Type", "application/octet-stream".into())],
            vec![(fresh_bytes.clone(), Duration::ZERO)],
        );
        let fresh_model = http_test_model(
            fresh_server.repository_url.clone(),
            fresh_bytes.len() as u64,
        );
        let fresh_paths = temporary_paths_for(fresh_model);
        fs::create_dir_all(&fresh_paths.directory).unwrap();
        let fresh_operation = InstallOperation::new(fresh_model, 0);
        let client = Client::builder().no_proxy().build().unwrap();

        assert_eq!(
            download_attempt(
                &client,
                fresh_model,
                &fresh_paths,
                &fresh_operation,
                &accepting_channel(),
            )
            .await
            .unwrap(),
            fresh_bytes.len() as u64
        );
        assert_eq!(fs::read(&fresh_paths.partial).unwrap(), fresh_bytes);
        assert!(!fresh_server
            .request()
            .to_ascii_lowercase()
            .contains("range:"));
        assert_eq!(
            fresh_operation.snapshot().downloaded_bytes,
            fresh_model.download_size
        );

        let complete = b"resumed model data".to_vec();
        let prefix_length = 7;
        let resume_server = HttpTestServer::start(
            "206 Partial Content",
            &[(
                "Content-Range",
                format!(
                    "bytes {}-{}/{}",
                    prefix_length,
                    complete.len() - 1,
                    complete.len()
                ),
            )],
            vec![(complete[prefix_length..].to_vec(), Duration::ZERO)],
        );
        let resume_model =
            http_test_model(resume_server.repository_url.clone(), complete.len() as u64);
        let resume_paths = temporary_paths_for(resume_model);
        fs::create_dir_all(&resume_paths.directory).unwrap();
        fs::write(&resume_paths.partial, &complete[..prefix_length]).unwrap();
        let resume_operation = InstallOperation::new(resume_model, prefix_length as u64);

        download_attempt(
            &client,
            resume_model,
            &resume_paths,
            &resume_operation,
            &accepting_channel(),
        )
        .await
        .unwrap();
        assert_eq!(fs::read(&resume_paths.partial).unwrap(), complete);
        assert!(resume_server
            .request()
            .to_ascii_lowercase()
            .contains(&format!("range: bytes={prefix_length}-")));

        fs::remove_dir_all(fresh_paths.directory).unwrap();
        fs::remove_dir_all(resume_paths.directory).unwrap();
    }

    #[tokio::test]
    async fn model_install_completes_verified_atomic_lifecycle() {
        let bytes = b"complete verified model artifact".to_vec();
        let checksum = format!("{:x}", Sha256::digest(&bytes));
        let server = HttpTestServer::start(
            "200 OK",
            &[("Content-Type", "application/octet-stream".into())],
            vec![(bytes.clone(), Duration::ZERO)],
        );
        let model =
            http_test_model_with_sha(server.repository_url.clone(), bytes.len() as u64, checksum);
        let paths = temporary_paths_for(model);
        let operation = Arc::new(InstallOperation::new(model, 0));

        install_model(model, &paths, &operation, &accepting_channel())
            .await
            .unwrap();

        assert_eq!(fs::read(&paths.model).unwrap(), bytes);
        assert!(!paths.partial.exists());
        assert!(!paths.partial_metadata.exists());
        assert!(!paths.install_metadata_temporary.exists());

        let metadata = metadata_from(&paths.install_metadata).unwrap();
        assert!(metadata.matches_model(model));
        assert!(metadata.installed_at.is_some());
        assert_eq!(
            fs::read_to_string(&paths.license).unwrap(),
            include_str!("../licenses/LICENSE-QWEN.txt")
        );
        assert_eq!(
            fs::read_to_string(&paths.notice).unwrap(),
            model.notice_text
        );
        assert_eq!(operation.snapshot().status, LocalModelStatus::Installed);
        assert_eq!(
            inspect_files_with_expected_size(&paths, model, model.download_size).status,
            LocalModelStatus::Installed
        );

        fs::remove_dir_all(paths.directory).unwrap();
    }

    #[tokio::test]
    async fn model_install_retries_transient_download_failures_to_the_limit() {
        let server =
            HttpTestServer::start_repeated_error("503 Service Unavailable", MAX_DOWNLOAD_ATTEMPTS);
        let model = http_test_model(server.repository_url.clone(), 1);
        let paths = temporary_paths_for(model);
        let operation = Arc::new(InstallOperation::new(model, 0));

        let error = install_model(model, &paths, &operation, &accepting_channel())
            .await
            .unwrap_err();

        assert_eq!(error.code, "download_failed");
        assert_eq!(server.request_count(), MAX_DOWNLOAD_ATTEMPTS);
        assert!(!paths.model.exists());
        assert!(!paths.install_metadata.exists());
        fs::remove_dir_all(paths.directory).unwrap();
    }

    #[tokio::test]
    async fn model_download_restarts_when_server_ignores_range_and_rejects_truncation() {
        let complete = b"replacement artifact".to_vec();
        let restart_server =
            HttpTestServer::start("200 OK", &[], vec![(complete.clone(), Duration::ZERO)]);
        let model = http_test_model(restart_server.repository_url.clone(), complete.len() as u64);
        let paths = temporary_paths_for(model);
        fs::create_dir_all(&paths.directory).unwrap();
        fs::write(&paths.partial, b"stale").unwrap();
        let operation = InstallOperation::new(model, 5);
        let client = Client::builder().no_proxy().build().unwrap();

        download_attempt(&client, model, &paths, &operation, &accepting_channel())
            .await
            .unwrap();
        assert_eq!(fs::read(&paths.partial).unwrap(), complete);
        assert!(restart_server
            .request()
            .to_ascii_lowercase()
            .contains("range: bytes=5-"));

        let truncated_server =
            HttpTestServer::start("200 OK", &[], vec![(b"short".to_vec(), Duration::ZERO)]);
        let truncated_model = http_test_model(truncated_server.repository_url.clone(), 10);
        let truncated_paths = temporary_paths_for(truncated_model);
        fs::create_dir_all(&truncated_paths.directory).unwrap();
        let truncated_operation = InstallOperation::new(truncated_model, 0);
        assert_eq!(
            download_attempt(
                &client,
                truncated_model,
                &truncated_paths,
                &truncated_operation,
                &accepting_channel(),
            )
            .await
            .unwrap_err()
            .code,
            "incomplete_download"
        );
        assert_eq!(fs::read(&truncated_paths.partial).unwrap(), b"short");

        fs::remove_dir_all(paths.directory).unwrap();
        fs::remove_dir_all(truncated_paths.directory).unwrap();
    }

    #[tokio::test]
    async fn cancelling_an_in_flight_model_download_preserves_the_partial_file() {
        let server = HttpTestServer::start(
            "200 OK",
            &[],
            vec![
                (b"first".to_vec(), Duration::ZERO),
                (b"second".to_vec(), Duration::from_millis(300)),
            ],
        );
        let model = http_test_model(server.repository_url.clone(), 11);
        let paths = temporary_paths_for(model);
        fs::create_dir_all(&paths.directory).unwrap();
        let operation = Arc::new(InstallOperation::new(model, 0));
        let task_operation = Arc::clone(&operation);
        let task_paths = paths.clone();
        let task = tokio::spawn(async move {
            let client = Client::builder().no_proxy().build().unwrap();
            download_attempt(
                &client,
                model,
                &task_paths,
                &task_operation,
                &accepting_channel(),
            )
            .await
        });

        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if file_size(&paths.partial).unwrap_or(0) >= 5 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        operation.cancellation.cancel();
        assert_eq!(task.await.unwrap().unwrap_err().code, "cancelled");
        assert_eq!(fs::read(&paths.partial).unwrap(), b"first");

        fs::remove_dir_all(paths.directory).unwrap();
    }
}
