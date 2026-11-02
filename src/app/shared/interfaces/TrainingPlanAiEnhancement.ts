import { AiErrorDetails, AiProvenance } from './Ai';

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

export interface TrainingPlanAiEnhancement {
    training_plan_id: string;
    status: TrainingPlanAiStatus;
    output: TrainingPlanAiOutput | null;
    generation_id: string;
    runtime_request_id: string | null;
    error: AiErrorDetails | null;
    provenance: AiProvenance;
}

export interface TrainingPlanAiStatusEvent {
    training_plan_id: string;
    status: TrainingPlanAiStatus;
}
