export type LocalModelStatus =
    | 'not_installed'
    | 'partial'
    | 'downloading'
    | 'verifying'
    | 'cancelling'
    | 'installed'
    | 'corrupt';

export type LocalModelTier = 'lightweight' | 'balanced' | 'large';

export interface LocalModelInfo {
    model_id: string;
    tier: LocalModelTier;
    display_name: string;
    creator: string;
    parameter_count: string;
    format: string;
    quantization: string;
    license: string;
    source_url: string;
    artifact_url: string;
    license_url: string;
    source_revision: string;
    sha256: string;
    expected_size_bytes: number;
    installed_size_bytes: number | null;
    downloaded_bytes: number;
    available_space_bytes: number | null;
    install_directory: string;
    model_path: string;
    installed_at: string | null;
    status: LocalModelStatus;
}

export interface LocalModelCatalogInfo {
    selected_model_id: string;
    install_base_directory: string;
    models: LocalModelInfo[];
}

export interface ModelInstallEvent {
    model_id: string;
    status: LocalModelStatus;
    downloaded_bytes: number;
    total_bytes: number;
}

export interface ModelManagerError {
    code: string;
    message: string;
}

export type LocalAiRuntimeStatus =
    | 'unavailable'
    | 'unloaded'
    | 'loading'
    | 'ready'
    | 'generating'
    | 'unloading'
    | 'error';

export interface AiEngineError {
    code: string;
    message: string;
    retryable: boolean;
}

export interface LocalAiRuntimeInfo {
    status: LocalAiRuntimeStatus;
    modelId: string;
    modelRevision: string;
    activeRequestId: string | null;
    queuedRequestCount: number;
    loadedAt: string | null;
    lastUsedAt: string | null;
    hardwareAccelerationEnabled: boolean;
    computeBackend: 'cpu' | 'vulkan' | 'metal' | null;
    computeDevice: string | null;
    error: AiEngineError | null;
}

export interface LocalAiHealthCheckResult {
    runtimeInfo: LocalAiRuntimeInfo;
    totalDurationMs: number;
    loadDurationMs: number;
    promptEvaluationDurationMs: number;
    generationDurationMs: number;
    promptTokens: number;
    completionTokens: number;
    tokensPerSecond: number;
    computeBackend: 'cpu' | 'vulkan' | 'metal';
    computeDevice: string | null;
    samplingSeed: number | null;
    coldStart: boolean;
}
