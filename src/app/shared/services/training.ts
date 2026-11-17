import { Injectable } from '@angular/core';
import { TrainingPlan } from '../interfaces/TrainingPlan';
import { TrainingWeek } from '../interfaces/TrainingWeek';
import { Workout } from '../interfaces/Workout';
import { invoke } from '@tauri-apps/api/core';
import { DailyChallenge } from '../interfaces/DailyChallenge';
import { AnalysisFeedbackGroup } from '../interfaces/AnalysisFeedback';
import { OverallScores } from '../interfaces/OverallScores';
import {
    CoachingStyle,
    FeedbackDetail,
    TrainingIntensity,
} from '../interfaces/User';
import { TrainingPlanOption } from '../interfaces/TrainingPlanOption';
import { GeneratedTrainingPlan } from '../interfaces/TrainingPlan';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import {
    TrainingPlanAiEnhancement,
    TrainingPlanAiStatusEvent,
} from '../interfaces/TrainingPlanAiEnhancement';

@Injectable({
    providedIn: 'root',
})
export class Training {
    getAllTrainingPlans(): Promise<TrainingPlan[]> {
        return invoke('get_all_training_plans');
    }

    getAllTrainingPlanAiEnhancements(): Promise<TrainingPlanAiEnhancement[]> {
        return invoke('get_all_training_plan_ai_enhancements');
    }

    getTrainingPlanAiEnhancement(
        trainingPlanId: string,
    ): Promise<TrainingPlanAiEnhancement | null> {
        return invoke('get_training_plan_ai_enhancement', { trainingPlanId });
    }

    listenToTrainingPlanAiStatusChanges(
        handler: (event: TrainingPlanAiStatusEvent) => void,
    ): Promise<UnlistenFn> {
        return listen<TrainingPlanAiStatusEvent>(
            'training_plan_ai_status_changed',
            (event) => handler(event.payload),
        );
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
        carClass: string,
        feedbackDetailLevel: FeedbackDetail,
    ): Promise<AnalysisFeedbackGroup> {
        return invoke('get_overall_feedbacks', {
            gameId,
            carClass,
            feedbackDetailLevel,
        });
    }

    getTrainingPlanOptions(
        gameId: string,
        carClass: string,
    ): Promise<TrainingPlanOption[]> {
        return invoke('get_training_plan_options', { gameId, carClass });
    }

    generateTrainingPlan(
        gameId: string,
        carClass: string,
        focusMetricId: string,
        coachingStyle: CoachingStyle,
        trainingPlanIntensity: TrainingIntensity,
    ): Promise<GeneratedTrainingPlan> {
        return invoke('generate_training_plan', {
            gameId,
            carClass,
            focusMetricId,
            coachingStyle,
            trainingPlanIntensity,
        });
    }

    cancelTrainingPlan(trainingPlanId: string): Promise<void> {
        return invoke('cancel_training_plan', { trainingPlanId });
    }

    markTrainingPlanResultSeen(trainingPlanId: string): Promise<void> {
        return invoke('mark_training_plan_result_seen', { trainingPlanId });
    }

    // returns overall scores to display the skill and consistency scores
    getOverallScores(gameId: string): Promise<OverallScores> {
        return invoke('get_overall_scores', { gameId });
    }
}
