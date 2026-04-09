import { TrainingPlan } from './TrainingPlan';
import { TrainingWeek } from './TrainingWeek';
import { Workout } from './Workout';

export interface TrainingProgress {
    trainingPlan: TrainingPlan;
    trainingWeek: TrainingWeek;
    workouts: Workout[];
}
