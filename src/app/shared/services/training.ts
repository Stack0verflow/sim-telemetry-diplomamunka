import { Injectable } from '@angular/core';
import { TrainingPlan } from '../interfaces/TrainingPlan';
import { TrainingWeek } from '../interfaces/TrainingWeek';
import { Workout } from '../interfaces/Workout';
import { invoke } from '@tauri-apps/api/core';
import { DailyChallenge } from '../interfaces/DailyChallenge';
import { AnalysisFeedbackGroup } from '../interfaces/AnalysisFeedback';

@Injectable({
    providedIn: 'root',
})
export class Training {
    getAllTrainingPlans(): Promise<TrainingPlan[]> {
        return invoke('get_all_training_plans');
    }

    getAllTrainingWeeks(): Promise<TrainingWeek[]> {
        return invoke('get_all_training_weeks');
    }

    getAllWorkouts(): Promise<Workout[]> {
        return invoke('get_all_workouts');
    }

    getAllDailyChallenges(): Promise<DailyChallenge[]> {
        return invoke('get_all_daily_challenges');
    }

    // returns overall feedbacks to display the current training profile
    getOverallFeedbacks(gameId: string): Promise<AnalysisFeedbackGroup> {
        return invoke('get_overall_feedbacks', { gameId });
    }
}
