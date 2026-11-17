export interface AiErrorDetails {
    code: string;
    message: string;
    retryable: boolean;
}

export interface AiProvenance {
    model_id: string;
    model_revision: string;
    model_sha256: string | null;
    quantization: string | null;
    prompt_version: string;
    reasoning_mode: 'thinking' | 'non_thinking' | null;
    sampling_seed: number | null;
    requested_at: string;
    completed_at: string | null;
    latency_ms: number | null;
    load_duration_ms: number | null;
    generation_duration_ms: number | null;
    prompt_tokens: number | null;
    completion_tokens: number | null;
}
