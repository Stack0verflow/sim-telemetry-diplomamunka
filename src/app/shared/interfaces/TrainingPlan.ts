import { TrainingWeek } from './TrainingWeek';
import { Workout } from './Workout';

export const TRAINING_PLAN_STATUS = [
    'not started',
    'in progress',
    'finished',
    'cancelled',
] as const;
export type TrainingPlanStatus = (typeof TRAINING_PLAN_STATUS)[number];

export interface TrainingPlan {
    id: string;
    user_id: string | null;
    game_id: string;
    car_class: string;
    focus_metric_id: string;
    focus_metric_baseline_score: number | null;
    focus_metric_final_score: number | null;
    is_result_seen: boolean;
    name: string;
    description?: string;
    status: TrainingPlanStatus;
    created_at: string;
    last_updated_at?: string;
    started_at?: string;
    ended_at?: string;
}

export interface GeneratedTrainingPlan {
    training_plan: TrainingPlan;
    weeks: TrainingWeek[];
    workouts: Workout[];
}
