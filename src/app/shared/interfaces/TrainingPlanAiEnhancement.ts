export type TrainingPlanAiStatus =
    | 'pending'
    | 'completed'
    | 'failed'
    | 'not_available'
    | 'cancelled';

export interface TrainingPlanAiWorkoutEnhancement {
    workout_id: string;
    instructions: string;
    success_criteria: string;
}

export interface TrainingPlanAiWeekEnhancement {
    week_id: string;
    description: string;
    objective: string;
    workouts: TrainingPlanAiWorkoutEnhancement[];
}

export interface TrainingPlanAiOutput {
    plan_name: string;
    plan_description: string;
    weeks: TrainingPlanAiWeekEnhancement[];
}

export interface AiErrorDetails {
    code: string;
    message: string;
    retryable: boolean;
}

export interface TrainingPlanAiProvenance {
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

export interface TrainingPlanAiEnhancement {
    training_plan_id: string;
    status: TrainingPlanAiStatus;
    output: TrainingPlanAiOutput | null;
    generation_id: string;
    runtime_request_id: string | null;
    error: AiErrorDetails | null;
    provenance: TrainingPlanAiProvenance;
}

export interface TrainingPlanAiStatusEvent {
    training_plan_id: string;
    status: TrainingPlanAiStatus;
}
