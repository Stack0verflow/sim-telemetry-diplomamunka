import { Injectable } from '@angular/core';
import { TrainingPlan } from '../interfaces/TrainingPlan';
import { TrainingWeek } from '../interfaces/TrainingWeek';
import { Workout } from '../interfaces/Workout';
import { invoke } from '@tauri-apps/api/core';
import { DailyChallenge } from '../interfaces/DailyChallenge';
import { AnalysisFeedbackGroup } from '../interfaces/AnalysisFeedback';
import { OverallScores } from '../interfaces/OverallScores';
import { FeedbackDetail } from '../interfaces/User';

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
    getOverallFeedbacks(
        gameId: string,
        feedbackDetailLevel: FeedbackDetail,
    ): Promise<AnalysisFeedbackGroup> {
        return invoke('get_overall_feedbacks', {
            gameId,
            feedbackDetailLevel,
        });
    }

    // returns overall scores to display the skill and consistency scores
    getOverallScores(gameId: string): Promise<OverallScores> {
        return invoke('get_overall_scores', { gameId });
    }
}
