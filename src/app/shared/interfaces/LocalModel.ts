export type LocalModelStatus =
    | 'not_installed'
    | 'partial'
    | 'downloading'
    | 'verifying'
    | 'cancelling'
    | 'installed'
    | 'corrupt';

export interface LocalModelInfo {
    model_id: string;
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

export interface ModelInstallEvent {
    status: LocalModelStatus;
    downloaded_bytes: number;
    total_bytes: number;
}

export interface ModelManagerError {
    code: string;
    message: string;
}
