import { TrainingIntensity } from './User';
import { TrainingPlan } from './TrainingPlan';
import { TrainingWeek } from './TrainingWeek';
import { Workout } from './Workout';

export interface TrainingPlanReview {
    plan: TrainingPlan;
    weeks: TrainingWeek[];
    workouts: Workout[];
    score_difference: number | null;
    summary: string;
    current_intensity: TrainingIntensity;
    recommended_intensity: Exclude<TrainingIntensity, 'dev'> | null;
}
