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

// local model metadata and installation information
const MODEL_ID: &str = "qwen3.5-4b-q4-k-m";
const MODEL_NAME: &str = "Qwen3.5-4B";
const MODEL_CREATOR: &str = "Qwen / Alibaba Cloud";
const MODEL_PARAMETERS: &str = "4B";
const MODEL_FORMAT: &str = "GGUF";
const MODEL_QUANTIZATION: &str = "Q4_K_M";
const MODEL_LICENSE: &str = "Apache-2.0";
const MODEL_FILE_NAME: &str = "Qwen3.5-4B-Q4_K_M.gguf";
/** The size of the model file in bytes */
const MODEL_DOWNLOAD_SIZE: u64 = 2707513696;
const MODEL_SHA256: &str = "25082a7dd3776cc3c741c6347d3bd04523f05796607b3fbc32fa3a25dfa1418c";
const MODEL_REVISION: &str = "f9f88ac3e234be915e23811a6d28ea287bdb927e";
const MODEL_SOURCE_URL: &str = "https://huggingface.co/Qwen/Qwen3.5-4B";
const MODEL_REPOSITORY_URL: &str = "https://huggingface.co/lmstudio-community/Qwen3.5-4B-GGUF";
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
    pub install_base_directory: String,
    pub install_directory: String,
    pub model_path: String,
    pub installed_at: Option<String>,
    pub status: LocalModelStatus,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelInstallEvent {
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
    cancellation: CancellationToken,
    progress: Mutex<OperationProgress>,
}

impl InstallOperation {
    /** Creates a new `InstallOperation` with the given initial downloaded bytes. */
    fn new(downloaded_bytes: u64) -> Self {
        Self {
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
            status,
            downloaded_bytes,
            total_bytes: MODEL_DOWNLOAD_SIZE,
        });
    }
}

#[derive(Default)]
pub struct LocalModelState {
    active_install: Mutex<Option<Arc<InstallOperation>>>,
    lifecycle_operation: tokio::sync::Mutex<()>,
}

#[derive(Debug)]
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
    fn from_directory(directory: PathBuf) -> Self {
        Self {
            model: directory.join(MODEL_FILE_NAME),
            partial: directory.join(format!("{MODEL_FILE_NAME}.part")),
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

/** Represents the preferred location for the local AI model installation. */
#[derive(Debug, Deserialize, Serialize)]
struct ModelLocationPreference {
    schema_version: u32,
    base_directory: String,
}

impl ArtifactMetadata {
    /** Returns the current artifact metadata for the model. */
    fn current(installed_at: Option<String>) -> Self {
        Self {
            schema_version: INSTALL_METADATA_SCHEMA_VERSION,
            model_id: MODEL_ID.to_string(),
            source_revision: MODEL_REVISION.to_string(),
            file_name: MODEL_FILE_NAME.to_string(),
            expected_size_bytes: MODEL_DOWNLOAD_SIZE,
            sha256: MODEL_SHA256.to_string(),
            installed_at,
        }
    }

    /** Checks if the metadata matches the current model. */
    fn matches_current_model(&self) -> bool {
        self.schema_version == INSTALL_METADATA_SCHEMA_VERSION
            && self.model_id == MODEL_ID
            && self.source_revision == MODEL_REVISION
            && self.file_name == MODEL_FILE_NAME
            && self.expected_size_bytes == MODEL_DOWNLOAD_SIZE
            && self.sha256.eq_ignore_ascii_case(MODEL_SHA256)
    }
}

#[derive(Debug)]
struct FileState {
    status: LocalModelStatus,
    installed_size_bytes: Option<u64>,
    downloaded_bytes: u64,
    installed_at: Option<String>,
}

fn model_download_url() -> String {
    format!("{MODEL_REPOSITORY_URL}/resolve/{MODEL_REVISION}/{MODEL_FILE_NAME}")
}

fn model_artifact_url() -> String {
    format!("{MODEL_REPOSITORY_URL}/blob/{MODEL_REVISION}/{MODEL_FILE_NAME}")
}

fn model_license_url() -> String {
    format!("{MODEL_SOURCE_URL}/blob/main/LICENSE")
}

#[tauri::command]
pub fn get_local_model_info(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
) -> Result<LocalModelInfo, ModelManagerError> {
    build_model_info(&app_handle, state.inner())
}

#[tauri::command]
pub async fn set_local_model_installation_base(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    ai_state: State<'_, LocalAiState>,
    base_directory: String,
) -> Result<LocalModelInfo, ModelManagerError> {
    // try to acquire the lifecycle lock to ensure no other model operation is in progress
    let _lifecycle_guard = state.lifecycle_operation.try_lock().map_err(|_| {
        ModelManagerError::new(
            "operation_in_progress",
            "Another model operation is already in progress",
        )
    })?;

    let selected_base = validate_installation_base(&base_directory)?;
    let current_base = installation_base_directory(&app_handle)?;
    let current_info = build_model_info(&app_handle, state.inner())?;

    if paths_refer_to_same_directory(&selected_base, &current_base) {
        return Ok(current_info);
    }

    if current_info.status != LocalModelStatus::NotInstalled {
        return Err(ModelManagerError::new(
            "model_files_present",
            "Remove the existing local model files before changing the installation location",
        ));
    }

    write_location_preference(&location_preference_path(&app_handle)?, &selected_base)?;

    let info = build_model_info(&app_handle, state.inner())?;
    ai_state.set_model_available(info.status == LocalModelStatus::Installed);

    Ok(info)
}

#[tauri::command]
pub async fn uninstall_local_model(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    ai_state: State<'_, LocalAiState>,
) -> Result<LocalModelInfo, ModelManagerError> {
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

    let paths = model_paths(&app_handle)?;
    ai_state.cancel_all_and_unload().await.map_err(|e| {
        ModelManagerError::new(
            &e.code,
            "The local AI runtime could not be unloaded. The model files were retained.",
        )
    })?;

    if let Err(error) = remove_managed_artifacts(&paths) {
        ai_state.set_model_available(installed_model_path(&app_handle).is_ok());
        return Err(error);
    }
    ai_state.set_model_available(false);

    tracing::info!(model_id = MODEL_ID, "Local AI model uninstalled");

    build_model_info(&app_handle, state.inner())
}

#[tauri::command]
pub fn cancel_local_model_install(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
) -> Result<LocalModelInfo, ModelManagerError> {
    if let Some(operation) = active_operation(state.inner()) {
        operation.cancellation.cancel();
        if let Ok(mut progress) = operation.progress.lock() {
            progress.status = LocalModelStatus::Cancelling;
        }
    }

    build_model_info(&app_handle, state.inner())
}

#[tauri::command]
pub async fn install_local_model(
    app_handle: AppHandle,
    state: State<'_, LocalModelState>,
    ai_state: State<'_, LocalAiState>,
    on_event: Channel<ModelInstallEvent>,
) -> Result<LocalModelInfo, ModelManagerError> {
    let _lifecycle_guard = state.lifecycle_operation.try_lock().map_err(|_| {
        ModelManagerError::new(
            "operation_in_progress",
            "Another model operation is already in progress",
        )
    })?;

    let current_info = build_model_info(&app_handle, state.inner())?;
    if current_info.status == LocalModelStatus::Installed {
        return Ok(current_info);
    }

    let paths = model_paths(&app_handle)?;

    let operation = Arc::new(InstallOperation::new(current_info.downloaded_bytes));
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
        model_id = MODEL_ID,
        resumed_bytes = current_info.downloaded_bytes,
        "Local AI model installation started"
    );

    let result = install_model(&paths, &operation, &on_event).await;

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

    let info = build_model_info(&app_handle, state.inner())?;
    ai_state.set_model_available(info.status == LocalModelStatus::Installed);

    tracing::info!(
        model_id = MODEL_ID,
        installed_size_bytes = ?info.installed_size_bytes,
        "Local AI model installation completed"
    );

    Ok(info)
}

/** Returns the ID of the local AI model. */
pub(crate) fn local_model_id() -> &'static str {
    MODEL_ID
}

/** Returns the source revision of the local AI model. */
pub(crate) fn local_model_revision() -> &'static str {
    MODEL_REVISION
}

/** Returns the path to the installed local AI model. */
pub(crate) fn installed_model_path(app_handle: &AppHandle) -> Result<PathBuf, ModelManagerError> {
    let state = app_handle.state::<LocalModelState>();
    let info = build_model_info(app_handle, state.inner())?;
    if info.status != LocalModelStatus::Installed {
        return Err(ModelManagerError::new(
            "model_not_installed",
            "The local AI model is not installed",
        ));
    }

    Ok(PathBuf::from(info.model_path))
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

/** Returns the installation base directory for the local AI model. */
fn installation_base_directory(app_handle: &AppHandle) -> Result<PathBuf, ModelManagerError> {
    read_location_preference(
        &location_preference_path(app_handle)?,
        default_installation_base(app_handle)?,
    )
}

/** Returns the user's preferred installation base directory for the local AI model, or the default if not set. */
fn read_location_preference(
    preference_path: &Path,
    default_base: PathBuf,
) -> Result<PathBuf, ModelManagerError> {
    let content = match fs::read(preference_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(default_base),
        Err(error) => {
            return Err(ModelManagerError::io(
                "Failed to read the model location preference",
                error,
            ))
        }
    };

    let preference: ModelLocationPreference =
        serde_json::from_slice(&content).map_err(|error| {
            ModelManagerError::new(
                "configuration_error",
                format!("The model location preference is invalid: {error}"),
            )
        })?;

    let base_directory = PathBuf::from(preference.base_directory.trim());
    if preference.schema_version != LOCATION_PREFERENCE_SCHEMA_VERSION
        || !base_directory.is_absolute()
    {
        return Err(ModelManagerError::new(
            "configuration_error",
            "The model location preference is invalid",
        ));
    }

    Ok(base_directory)
}

/**
 * Writes the user's preferred installation location metadata for the local AI model to the
 * specified location. Creates the necessary directories and files if they do not exist,
 * then writes the preference data to the file.
 */
fn write_location_preference(
    preference_path: &Path,
    base_directory: &Path,
) -> Result<(), ModelManagerError> {
    let preference = ModelLocationPreference {
        schema_version: LOCATION_PREFERENCE_SCHEMA_VERSION,
        base_directory: base_directory.to_string_lossy().into_owned(),
    };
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
    let mut file = fs::File::create(preference_path).map_err(|error| {
        ModelManagerError::io("Failed to save the model location preference", error)
    })?;
    file.write_all(&serialized).map_err(|error| {
        ModelManagerError::io("Failed to save the model location preference", error)
    })?;
    file.sync_all().map_err(|error| {
        ModelManagerError::io("Failed to save the model location preference", error)
    })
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

/** Returns the model paths for the local AI model based on the given installation base directory. */
fn model_paths_from_base(base_directory: PathBuf) -> ModelPaths {
    ModelPaths::from_directory(base_directory.join("ai").join("models").join(MODEL_ID))
}

/** Returns the model paths for the local AI model based on the application's installation base directory. */
fn model_paths(app_handle: &AppHandle) -> Result<ModelPaths, ModelManagerError> {
    let base_directory = installation_base_directory(app_handle)?;

    Ok(model_paths_from_base(base_directory))
}

fn metadata_from(path: &Path) -> Option<ArtifactMetadata> {
    fs::read(path)
        .ok()
        .and_then(|content| serde_json::from_slice(&content).ok())
}

fn file_size(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().map(|metadata| metadata.len())
}

fn inspect_files(paths: &ModelPaths) -> FileState {
    inspect_files_with_expected_size(paths, MODEL_DOWNLOAD_SIZE)
}

fn inspect_files_with_expected_size(paths: &ModelPaths, expected_size: u64) -> FileState {
    let installed_size = file_size(&paths.model);
    let partial_size = file_size(&paths.partial);
    let installed_metadata = metadata_from(&paths.install_metadata);
    let partial_metadata = metadata_from(&paths.partial_metadata);

    if let Some(size) = installed_size {
        let valid_metadata = installed_metadata
            .as_ref()
            .is_some_and(ArtifactMetadata::matches_current_model);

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
            .is_some_and(ArtifactMetadata::matches_current_model);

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

fn build_model_info(
    app_handle: &AppHandle,
    state: &LocalModelState,
) -> Result<LocalModelInfo, ModelManagerError> {
    let install_base_directory = installation_base_directory(app_handle)?;
    let paths = model_paths(app_handle)?;
    let mut file_state = inspect_files(&paths);

    if let Some(operation) = active_operation(state) {
        let progress = operation.snapshot();
        file_state.status = progress.status;
        file_state.downloaded_bytes = progress.downloaded_bytes;
    }

    Ok(LocalModelInfo {
        model_id: MODEL_ID.to_string(),
        display_name: MODEL_NAME.to_string(),
        creator: MODEL_CREATOR.to_string(),
        parameter_count: MODEL_PARAMETERS.to_string(),
        format: MODEL_FORMAT.to_string(),
        quantization: MODEL_QUANTIZATION.to_string(),
        license: MODEL_LICENSE.to_string(),
        source_url: MODEL_SOURCE_URL.to_string(),
        artifact_url: model_artifact_url(),
        license_url: model_license_url(),
        source_revision: MODEL_REVISION.to_string(),
        sha256: MODEL_SHA256.to_string(),
        expected_size_bytes: MODEL_DOWNLOAD_SIZE,
        installed_size_bytes: file_state.installed_size_bytes,
        downloaded_bytes: file_state.downloaded_bytes,
        available_space_bytes: available_space(&paths.directory),
        install_base_directory: install_base_directory.to_string_lossy().into_owned(),
        install_directory: paths.directory.to_string_lossy().into_owned(),
        model_path: paths.model.to_string_lossy().into_owned(),
        installed_at: file_state.installed_at,
        status: file_state.status,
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
fn prepare_partial_file(paths: &ModelPaths) -> Result<u64, ModelManagerError> {
    let file_state = inspect_files(paths);

    if file_state.status == LocalModelStatus::Corrupt {
        remove_managed_artifacts(paths)?;
        fs::create_dir_all(&paths.directory)
            .map_err(|error| ModelManagerError::io("Failed to recreate model directory", error))?;
    }

    let current_size = file_size(&paths.partial).unwrap_or(0);
    let valid_partial_metadata = metadata_from(&paths.partial_metadata)
        .is_some_and(|metadata| metadata.matches_current_model());

    if current_size > MODEL_DOWNLOAD_SIZE || (current_size > 0 && !valid_partial_metadata) {
        remove_file_if_present(&paths.partial)?;
        remove_file_if_present(&paths.partial_metadata)?;
    }

    if !paths.partial.exists() {
        fs::File::create(&paths.partial)
            .map_err(|error| ModelManagerError::io("Failed to create partial model file", error))?;
    }
    write_metadata(&paths.partial_metadata, &ArtifactMetadata::current(None))?;

    Ok(file_size(&paths.partial).unwrap_or(0))
}

/**
 * Checks if there is enough free space for the model download.
 *
 * # Returns
 * Ok(()) if there is enough free space, otherwise an error indicating insufficient space.
*/
fn ensure_free_space(paths: &ModelPaths, downloaded_bytes: u64) -> Result<(), ModelManagerError> {
    let Some(free_space) = available_space(&paths.directory) else {
        return Ok(());
    };

    let required = MODEL_DOWNLOAD_SIZE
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
/**
 * Attempts to download the model, resuming if possible.
 *
 * # Returns
 * The number of bytes downloaded so far, or an error if the download failed or was cancelled.
 */
async fn download_attempt(
    client: &Client,
    paths: &ModelPaths,
    operation: &InstallOperation,
    on_event: &Channel<ModelInstallEvent>,
) -> Result<u64, ModelManagerError> {
    if operation.cancellation.is_cancelled() {
        return Err(ModelManagerError::cancelled());
    }

    let mut downloaded_bytes = file_size(&paths.partial).unwrap_or(0);
    if downloaded_bytes == MODEL_DOWNLOAD_SIZE {
        return Ok(downloaded_bytes);
    }

    let mut request = client.get(model_download_url());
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
    let append = downloaded_bytes > 0 && status == StatusCode::PARTIAL_CONTENT;

    if append {
        let expected_prefix = format!("bytes {downloaded_bytes}-");
        let content_range_valid = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with(&expected_prefix));

        if !content_range_valid {
            remove_file_if_present(&paths.partial)?;
            return Err(ModelManagerError::new(
                "invalid_resume_response",
                "The server returned an invalid resume range. Restarting the download...",
            ));
        }
    } else if !status.is_success() {
        return Err(ModelManagerError::new(
            "download_failed",
            format!("The server returned HTTP {status}"),
        ));
    } else if downloaded_bytes > 0 {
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

        if downloaded_bytes > MODEL_DOWNLOAD_SIZE {
            return Err(ModelManagerError::new(
                "invalid_download_size",
                "The downloaded model is larger than expected",
            ));
        }

        // notify progress periodically or when the download completes
        if last_notification.elapsed() >= Duration::from_millis(250)
            || downloaded_bytes == MODEL_DOWNLOAD_SIZE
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

    if downloaded_bytes != MODEL_DOWNLOAD_SIZE {
        return Err(ModelManagerError::new(
            "incomplete_download",
            format!(
                "The model download ended at {downloaded_bytes} of {MODEL_DOWNLOAD_SIZE} bytes"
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

async fn install_model(
    paths: &ModelPaths,
    operation: &Arc<InstallOperation>,
    on_event: &Channel<ModelInstallEvent>,
) -> Result<(), ModelManagerError> {
    reject_symlinked_model_directory(paths)?;
    fs::create_dir_all(&paths.directory)
        .map_err(|e| ModelManagerError::io("Failed to create model directory", e))?;
    let downloaded_bytes = prepare_partial_file(paths)?;
    ensure_free_space(paths, downloaded_bytes)?;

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
        match download_attempt(&client, paths, operation, on_event).await {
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
                            model_id = MODEL_ID,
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

    operation.update(LocalModelStatus::Verifying, MODEL_DOWNLOAD_SIZE, on_event);
    let verification_path = paths.partial.clone();
    let cancellation = operation.cancellation.clone();
    let checksum =
        tokio::task::spawn_blocking(move || sha256_file(&verification_path, &cancellation))
            .await
            .map_err(|e| ModelManagerError::new("verification_failed", e.to_string()))??;

    if !checksum.eq_ignore_ascii_case(MODEL_SHA256) {
        remove_file_if_present(&paths.partial)?;
        remove_file_if_present(&paths.partial_metadata)?;
        return Err(ModelManagerError::new(
            "checksum_mismatch",
            "The downloaded model failed its integrity check and was removed",
        ));
    }

    let installed_metadata = ArtifactMetadata::current(Some(Utc::now().to_rfc3339()));
    write_metadata(&paths.install_metadata_temporary, &installed_metadata)?;
    fs::write(&paths.license, include_str!("../licenses/LICENSE-QWEN.txt"))
        .map_err(|e| ModelManagerError::io("Failed to write model license", e))?;
    fs::write(&paths.notice, include_str!("../licenses/MODEL-NOTICE.txt"))
        .map_err(|e| ModelManagerError::io("Failed to write model notice", e))?;

    remove_file_if_present(&paths.model)?;
    fs::rename(&paths.partial, &paths.model)
        .map_err(|e| ModelManagerError::io("Failed to activate downloaded model", e))?;
    fs::rename(&paths.install_metadata_temporary, &paths.install_metadata)
        .map_err(|e| ModelManagerError::io("Failed to activate model metadata", e))?;
    let _ = remove_file_if_present(&paths.partial_metadata);

    operation.update(LocalModelStatus::Installed, MODEL_DOWNLOAD_SIZE, on_event);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /** Generates temporary model paths. */
    fn temporary_paths() -> ModelPaths {
        ModelPaths::from_directory(
            std::env::temp_dir().join(format!("sim-telemetry-model-test-{}", Uuid::new_v4())),
        )
    }

    /** Creates a file of the specified size at the given path. */
    fn create_sized_file(path: &Path, size: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = fs::File::create(path).unwrap();
        file.set_len(size).unwrap();
    }

    #[test]
    fn resolves_model_paths_below_the_selected_base() {
        let base = std::env::temp_dir().join("sim-telemetry-model-base");
        let paths = model_paths_from_base(base.clone());

        assert_eq!(
            paths.directory,
            base.join("ai").join("models").join(MODEL_ID)
        );
        assert_eq!(paths.model, paths.directory.join(MODEL_FILE_NAME));
    }

    #[test]
    fn persists_and_validates_model_location_preferences() {
        let root = std::env::temp_dir().join(format!(
            "sim-telemetry-model-location-test-{}",
            Uuid::new_v4()
        ));
        let default_base = root.join("default");
        let selected_base = root.join("selected");
        let preference_path = root.join("config").join(LOCATION_PREFERENCE_FILE_NAME);
        fs::create_dir_all(&selected_base).unwrap();

        assert_eq!(
            read_location_preference(&preference_path, default_base.clone()).unwrap(),
            default_base
        );

        let validated = validate_installation_base(selected_base.to_str().unwrap()).unwrap();
        write_location_preference(&preference_path, &validated).unwrap();
        assert!(paths_refer_to_same_directory(
            &read_location_preference(&preference_path, PathBuf::new()).unwrap(),
            &selected_base
        ));

        fs::write(&preference_path, b"not json").unwrap();
        assert_eq!(
            read_location_preference(&preference_path, PathBuf::new())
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
    fn inspects_absent_partial_installed_and_corrupt_artifacts() {
        let paths = temporary_paths();
        let expected_size = 256;
        assert_eq!(
            inspect_files_with_expected_size(&paths, expected_size).status,
            LocalModelStatus::NotInstalled
        );

        create_sized_file(&paths.partial, 128);
        write_metadata(&paths.partial_metadata, &ArtifactMetadata::current(None)).unwrap();

        let partial = inspect_files_with_expected_size(&paths, expected_size);
        assert_eq!(partial.status, LocalModelStatus::Partial);
        assert_eq!(partial.downloaded_bytes, 128);

        remove_file_if_present(&paths.partial).unwrap();
        remove_file_if_present(&paths.partial_metadata).unwrap();
        create_sized_file(&paths.model, expected_size);
        write_metadata(
            &paths.install_metadata,
            &ArtifactMetadata::current(Some("2026-10-25T12:00:00Z".to_string())),
        )
        .unwrap();

        let installed = inspect_files_with_expected_size(&paths, expected_size);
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
            inspect_files_with_expected_size(&paths, expected_size).status,
            LocalModelStatus::Corrupt
        );

        remove_managed_artifacts(&paths).unwrap();
        assert!(!paths.directory.exists());
    }

    #[test]
    fn stale_partial_metadata_is_discarded_before_installation() {
        let paths = temporary_paths();
        create_sized_file(&paths.partial, 128);
        let mut stale = ArtifactMetadata::current(None);
        stale.source_revision = "old-revision".to_string();
        write_metadata(&paths.partial_metadata, &stale).unwrap();

        assert_eq!(prepare_partial_file(&paths).unwrap(), 0);
        assert_eq!(file_size(&paths.partial), Some(0));
        assert!(metadata_from(&paths.partial_metadata)
            .unwrap()
            .matches_current_model());

        remove_managed_artifacts(&paths).unwrap();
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
}
