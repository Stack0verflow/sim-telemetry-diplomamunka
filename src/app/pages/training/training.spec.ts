import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Training } from './training';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Training as TrainingService } from '../../shared/services/training';
import { AnalysisFeedbackGroup } from '../../shared/interfaces/AnalysisFeedback';
import { User } from '../../shared/services/user';
import {
    DEFAULT_USER_SETTINGS,
    UserSettings,
} from '../../shared/interfaces/User';
import { Car as CarService } from '../../shared/services/car';
import { GeneratedTrainingPlan } from '../../shared/interfaces/TrainingPlan';

describe('Training', () => {
    let component: Training;
    let fixture: ComponentFixture<Training>;
    let trainingService: jasmine.SpyObj<TrainingService>;
    let settings: UserSettings;

    const emptyFeedback: AnalysisFeedbackGroup = {
        strengths: [],
        weaknesses: [],
        tips: [],
    };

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
        weeks: [
            {
                id: 'week-1',
                training_id: 'plan-a',
                week_number: 1,
                name: 'Week 1',
                status: 'not started',
                scheduled_start_date: '2026-08-31',
                scheduled_end_date: '2026-09-06',
            },
            {
                id: 'week-2',
                training_id: 'plan-a',
                week_number: 2,
                name: 'Week 2',
                status: 'not started',
                scheduled_start_date: '2026-09-07',
                scheduled_end_date: '2026-09-13',
            },
            {
                id: 'week-3',
                training_id: 'plan-a',
                week_number: 3,
                name: 'Week 3',
                status: 'not started',
                scheduled_start_date: '2026-09-14',
                scheduled_end_date: '2026-09-20',
            },
        ],
        workouts: [
            {
                id: 'workout-1',
                training_week_id: 'week-1',
                order_number: 1,
                name: 'Technique Drill',
                duration: 45,
                status: 'not started',
            },
            {
                id: 'workout-2',
                training_week_id: 'week-1',
                order_number: 2,
                name: 'Consistency Run',
                duration: 50,
                status: 'not started',
            },
            {
                id: 'workout-3',
                training_week_id: 'week-1',
                order_number: 3,
                name: 'Validation Run',
                duration: 60,
                status: 'not started',
            },
            {
                id: 'workout-4',
                training_week_id: 'week-2',
                order_number: 1,
                name: 'Technique Drill',
                duration: 45,
                status: 'not started',
            },
            {
                id: 'workout-5',
                training_week_id: 'week-2',
                order_number: 2,
                name: 'Consistency Run',
                duration: 50,
                status: 'not started',
            },
            {
                id: 'workout-6',
                training_week_id: 'week-2',
                order_number: 3,
                name: 'Validation Run',
                duration: 60,
                status: 'not started',
            },
            {
                id: 'workout-7',
                training_week_id: 'week-3',
                order_number: 1,
                name: 'Technique Drill',
                duration: 45,
                status: 'not started',
            },
            {
                id: 'workout-8',
                training_week_id: 'week-3',
                order_number: 2,
                name: 'Validation Run',
                duration: 50,
                status: 'not started',
            },
            {
                id: 'workout-9',
                training_week_id: 'week-3',
                order_number: 3,
                name: 'Validation Run',
                duration: 60,
                status: 'not started',
            },
        ],
    };

    beforeEach(async () => {
        const gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
        ]);
        const carService = jasmine.createSpyObj<CarService>('Car', [
            'getAllCars',
        ]);
        const sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
        ]);
        trainingService = jasmine.createSpyObj<TrainingService>('Training', [
            'getAllTrainingPlans',
            'getAllTrainingWeeks',
            'getAllWorkouts',
            'getAllDailyChallenges',
            'getOverallFeedbacks',
            'generateTrainingPlan',
            'cancelTrainingPlan',
        ]);
        settings = { ...DEFAULT_USER_SETTINGS };
        const userService = jasmine.createSpyObj<User>('User', ['getSettings']);
        userService.getSettings.and.callFake(() => settings);

        gameService.getAllGames.and.resolveTo([
            {
                id: 'game-a',
                name: 'Game A',
                abbreviation: 'ACC',
                is_auto_detected: false,
            },
            {
                id: 'game-b',
                name: 'Game B',
                abbreviation: 'LMU',
                is_auto_detected: false,
            },
        ]);
        carService.getAllCars.and.resolveTo([
            { id: 'car-a', name: 'Car A', class: 'GT3' },
            { id: 'car-b', name: 'Car B', class: 'Hypercar' },
        ]);
        sessionService.getAllSessions.and.resolveTo([
            { game_id: 'game-a', car_id: 'car-a' },
            { game_id: 'game-a', car_id: 'car-a' },
            { game_id: 'game-b', car_id: 'car-b' },
        ] as never);
        trainingService.getAllTrainingPlans.and.resolveTo([]);
        trainingService.getAllTrainingWeeks.and.resolveTo([]);
        trainingService.getAllWorkouts.and.resolveTo([]);
        trainingService.getAllDailyChallenges.and.resolveTo([]);
        trainingService.getOverallFeedbacks.and.resolveTo(emptyFeedback);
        trainingService.generateTrainingPlan.and.resolveTo(generatedPlan);
        trainingService.cancelTrainingPlan.and.resolveTo();

        await TestBed.configureTestingModule({
            imports: [Training],
            providers: [
                { provide: GameService, useValue: gameService },
                { provide: CarService, useValue: carService },
                { provide: SessionService, useValue: sessionService },
                { provide: TrainingService, useValue: trainingService },
                { provide: User, useValue: userService },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(Training);
        component = fixture.componentInstance;
    });

    async function initializeComponent(): Promise<void> {
        fixture.detectChanges();
        await fixture.whenStable();
    }

    it('loads feedback for the favorite game and most used car class', async () => {
        await initializeComponent();

        expect(component.selectedGame).toBe('Game A');
        expect(component.selectedCarClass).toBe('GT3');
        expect(trainingService.getOverallFeedbacks).toHaveBeenCalledWith(
            'game-a',
            'GT3',
            'balanced',
        );
    });

    it('passes the latest user settings and merges the generated hierarchy', async () => {
        await initializeComponent();
        settings = {
            ...settings,
            coaching_style: 'analytical',
            training_plan_intensity: 'intense',
        };

        await component.generateTrainingPlan('steering_smoothness');

        expect(trainingService.generateTrainingPlan).toHaveBeenCalledWith(
            'game-a',
            'GT3',
            'steering_smoothness',
            'analytical',
            'intense',
        );
        expect(component.trainingPlans).toEqual([generatedPlan.training_plan]);
        expect(component.trainingWeeks).toEqual(generatedPlan.weeks);
        expect(component.workouts).toEqual(generatedPlan.workouts);
    });

    it('displays the first not-started week with ordered workouts', async () => {
        await initializeComponent();
        await component.generateTrainingPlan('steering_smoothness');

        const progress = component.getCurrentTrainingProgress();

        expect(progress.training_plan.status).toBe('not started');
        expect(progress.training_week.id).toBe('week-1');
        expect(progress.workouts.map((workout) => workout.id)).toEqual([
            'workout-1',
            'workout-2',
            'workout-3',
        ]);
    });

    it('leaves training state unchanged when generation fails', async () => {
        await initializeComponent();

        component.trainingPlans = [{ id: 'existing-plan' } as never];
        component.trainingWeeks = [{ id: 'existing-week' } as never];
        component.workouts = [{ id: 'existing-workout' } as never];

        trainingService.generateTrainingPlan.and.rejectWith(
            'generation failed',
        );
        spyOn(console, 'error');

        await component.generateTrainingPlan('steering_smoothness');

        expect(component.trainingPlans).toEqual([
            { id: 'existing-plan' } as never,
        ]);
        expect(component.trainingWeeks).toEqual([
            { id: 'existing-week' } as never,
        ]);
        expect(component.workouts).toEqual([
            { id: 'existing-workout' } as never,
        ]);
    });

    it('cancels the plan and reloads plans and weeks without changing workouts', async () => {
        await initializeComponent();

        const cancelledPlan = {
            ...generatedPlan.training_plan,
            status: 'cancelled' as const,
            last_updated_at: '2026-09-02T12:00:00Z',
            ended_at: '2026-09-02T12:00:00Z',
        };

        const cancelledWeeks = generatedPlan.weeks.map((week) => ({
            ...week,
            status: 'cancelled' as const,
            last_updated_at: '2026-09-02T12:00:00Z',
            ended_at: '2026-09-02T12:00:00Z',
        }));

        const existingWorkouts = [...generatedPlan.workouts];
        component.workouts = existingWorkouts;

        trainingService.getAllTrainingPlans.and.resolveTo([cancelledPlan]);
        trainingService.getAllTrainingWeeks.and.resolveTo(cancelledWeeks);

        await component.cancelTrainingPlan('plan-a');

        expect(trainingService.cancelTrainingPlan).toHaveBeenCalledWith(
            'plan-a',
        );
        expect(component.trainingPlans).toEqual([cancelledPlan]);
        expect(component.trainingWeeks).toEqual(cancelledWeeks);
        expect(component.workouts).toBe(existingWorkouts);
    });

    it('preserves local state and does not reload when cancellation fails', async () => {
        await initializeComponent();

        const existingPlans = [{ id: 'existing-plan' } as never];
        const existingWeeks = [{ id: 'existing-week' } as never];
        const existingWorkouts = [{ id: 'existing-workout' } as never];
        component.trainingPlans = existingPlans;
        component.trainingWeeks = existingWeeks;
        component.workouts = existingWorkouts;

        const planLoadCount = trainingService.getAllTrainingPlans.calls.count();
        const weekLoadCount = trainingService.getAllTrainingWeeks.calls.count();

        trainingService.cancelTrainingPlan.and.rejectWith(
            'cancellation failed',
        );
        spyOn(console, 'error');

        await component.cancelTrainingPlan('existing-plan');

        // verify that the count of calls to getAllTrainingPlans and getAllTrainingWeeks has not increased
        expect(trainingService.getAllTrainingPlans.calls.count()).toBe(
            planLoadCount,
        );
        expect(trainingService.getAllTrainingWeeks.calls.count()).toBe(
            weekLoadCount,
        );

        expect(component.trainingPlans).toBe(existingPlans);
        expect(component.trainingWeeks).toBe(existingWeeks);
        expect(component.workouts).toBe(existingWorkouts);
        expect(console.error).toHaveBeenCalled();
    });
});
