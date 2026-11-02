export interface AiErrorDetails {
    code: string;
    message: string;
    retryable: boolean;
}

export interface AiProvenance {
    model_id: string;
    model_revision: string;
    prompt_version: string;
    requested_at: string;
    completed_at: string | null;
    latency_ms: number | null;
    load_duration_ms: number | null;
    generation_duration_ms: number | null;
    prompt_tokens: number | null;
    completion_tokens: number | null;
}
