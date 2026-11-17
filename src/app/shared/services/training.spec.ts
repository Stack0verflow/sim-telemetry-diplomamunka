import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { GeneratedTrainingPlan } from '../interfaces/TrainingPlan';
import { Training } from './training';

describe('Training', () => {
    let service: Training;
    let ipcCalls: Array<{
        command: string;
        payload?: Record<string, unknown>;
    }>;

    const generatedPlan: GeneratedTrainingPlan = {
        training_plan: {
            id: 'plan-a',
            user_id: null,
            game_id: 'game-a',
            car_class: 'GT3',
            focus_metric_id: 'steering_smoothness',
            focus_metric_baseline_score: 55,
            focus_metric_final_score: null,
            is_result_seen: false,
            name: 'Steering Smoothness Performance Program',
            status: 'not started',
            created_at: '2026-08-31T12:00:00Z',
        },
        weeks: [],
        workouts: [],
    };

    beforeEach(() => {
        ipcCalls = [];
        mockIPC((command, payload) => {
            ipcCalls.push({
                command,
                payload: payload as Record<string, unknown> | undefined,
            });
            if (command === 'get_all_training_plan_ai_enhancements') {
                return [];
            }
            if (command === 'get_training_plan_ai_enhancement') {
                return null;
            }
            return command === 'cancel_training_plan' ||
                command === 'mark_training_plan_result_seen'
                ? undefined
                : generatedPlan;
        });

        TestBed.configureTestingModule({});
        service = TestBed.inject(Training);
    });

    afterEach(() => clearMocks());

    it('forwards all training data lookup commands', async () => {
        await service.getAllTrainingPlans();
        await service.getAllTrainingPlanAiEnhancements();
        await service.getTrainingPlanAiEnhancement('plan-a');
        await service.getAllTrainingWeeks();
        await service.getAllWorkouts();
        await service.getAllDailyChallenges();
        await service.getOverallFeedbacks('game-a', 'GT3', 'detailed');
        await service.getTrainingPlanOptions('game-a', 'GT3');
        await service.getOverallScores('game-a');

        expect(ipcCalls).toEqual([
            { command: 'get_all_training_plans', payload: {} },
            {
                command: 'get_all_training_plan_ai_enhancements',
                payload: {},
            },
            {
                command: 'get_training_plan_ai_enhancement',
                payload: { trainingPlanId: 'plan-a' },
            },
            { command: 'get_all_training_weeks', payload: {} },
            { command: 'get_all_workouts', payload: {} },
            { command: 'get_all_daily_challenges', payload: {} },
            {
                command: 'get_overall_feedbacks',
                payload: {
                    gameId: 'game-a',
                    carClass: 'GT3',
                    feedbackDetailLevel: 'detailed',
                },
            },
            {
                command: 'get_training_plan_options',
                payload: { gameId: 'game-a', carClass: 'GT3' },
            },
            {
                command: 'get_overall_scores',
                payload: { gameId: 'game-a' },
            },
        ]);
    });

    it('invokes plan generation with the complete argument payload', async () => {
        const result = await service.generateTrainingPlan(
            'game-a',
            'GT3',
            'steering_smoothness',
            'analytical',
            'intense',
        );

        expect(ipcCalls).toEqual([
            {
                command: 'generate_training_plan',
                payload: {
                    gameId: 'game-a',
                    carClass: 'GT3',
                    focusMetricId: 'steering_smoothness',
                    coachingStyle: 'analytical',
                    trainingPlanIntensity: 'intense',
                },
            },
        ]);
        expect(result).toEqual(generatedPlan);
    });

    it('invokes training plan cancellation with the plan ID', async () => {
        await service.cancelTrainingPlan('plan-a');

        expect(ipcCalls).toEqual([
            {
                command: 'cancel_training_plan',
                payload: { trainingPlanId: 'plan-a' },
            },
        ]);
    });

    it('marks a training plan result as seen with the plan ID', async () => {
        await service.markTrainingPlanResultSeen('plan-a');

        expect(ipcCalls).toEqual([
            {
                command: 'mark_training_plan_result_seen',
                payload: { trainingPlanId: 'plan-a' },
            },
        ]);
    });
});
