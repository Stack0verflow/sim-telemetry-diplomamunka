import { TrainingPlan } from './TrainingPlan';
import { TrainingWeek } from './TrainingWeek';
import { Workout } from './Workout';

export interface TrainingProgress {
    training_plan: TrainingPlan;
    training_week: TrainingWeek;
    workouts: Workout[];
}
