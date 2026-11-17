export const WORKOUT_STATUS = [
    'not started',
    'in progress',
    'finished',
] as const;
export type WorkoutStatus = (typeof WORKOUT_STATUS)[number];

export interface Workout {
    id: string;
    training_week_id: string;
    order_number: number;
    name: string;
    description?: string;
    ai_success_criteria?: string;
    duration: number; // minutes
    layout_id?: string;
    status: WorkoutStatus;
    last_updated_at?: string;
    started_at?: string;
    ended_at?: string;
}
