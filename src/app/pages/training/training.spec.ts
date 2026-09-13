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
            'markTrainingPlanResultSeen',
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
        trainingService.markTrainingPlanResultSeen.and.resolveTo();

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

    it('builds the latest unseen finished review for the selected game and class', async () => {
        await initializeComponent();

        const olderPlan = {
            ...generatedPlan.training_plan,
            id: 'older-plan',
            status: 'finished' as const,
            focus_metric_final_score: 65,
            ended_at: '2026-09-01T12:00:00Z',
        };
        const latestPlan = {
            ...olderPlan,
            id: 'latest-plan',
            focus_metric_final_score: 75,
            ended_at: '2026-09-03T12:00:00Z',
        };
        const otherClassPlan = {
            ...latestPlan,
            id: 'other-class-plan',
            car_class: 'GT2',
            ended_at: '2026-09-04T12:00:00Z',
        };
        component.trainingPlans = [olderPlan, otherClassPlan, latestPlan];
        component.trainingWeeks = [
            {
                id: 'week-2',
                training_id: 'latest-plan',
                week_number: 2,
                name: 'Week 2',
                status: 'finished',
                scheduled_start_date: '2026-08-08',
                scheduled_end_date: '2026-08-14',
            },
            {
                id: 'week-1',
                training_id: 'latest-plan',
                week_number: 1,
                name: 'Week 1',
                status: 'finished',
                scheduled_start_date: '2026-08-01',
                scheduled_end_date: '2026-08-07',
            },
        ];
        component.workouts = [
            {
                id: 'workout-2',
                training_week_id: 'week-1',
                order_number: 2,
                name: 'Second',
                duration: 30,
                status: 'finished',
            },
            {
                id: 'workout-3',
                training_week_id: 'week-2',
                order_number: 1,
                name: 'Third',
                duration: 30,
                status: 'finished',
            },
            {
                id: 'workout-1',
                training_week_id: 'week-1',
                order_number: 1,
                name: 'First',
                duration: 30,
                status: 'finished',
            },
        ];

        const review = component.getFinishedTrainingPlanReview();

        expect(review?.plan.id).toBe('latest-plan');
        expect(review?.weeks.map((w) => w.id)).toEqual(['week-1', 'week-2']);
        expect(review?.workouts.map((w) => w.id)).toEqual([
            'workout-1',
            'workout-2',
            'workout-3',
        ]);
        expect(review?.score_difference).toBe(20);
        expect(review?.recommended_intensity).toBeNull();
    });

    it('does not fall back to an older unseen review when the latest result was seen', async () => {
        await initializeComponent();

        component.trainingPlans = [
            {
                ...generatedPlan.training_plan,
                id: 'older-plan',
                status: 'finished',
                ended_at: '2026-09-01T12:00:00Z',
            },
            {
                ...generatedPlan.training_plan,
                id: 'latest-plan',
                status: 'finished',
                is_result_seen: true,
                ended_at: '2026-09-02T12:00:00Z',
            },
        ];

        expect(component.getFinishedTrainingPlanReview()).toBeNull();
    });

    it('gives active training progress precedence over a finished review', async () => {
        await initializeComponent();

        component.trainingPlans = [
            generatedPlan.training_plan,
            {
                ...generatedPlan.training_plan,
                id: 'finished-plan',
                status: 'finished',
                focus_metric_final_score: 80,
                ended_at: '2026-09-02T12:00:00Z',
            },
        ];

        expect(component.getFinishedTrainingPlanReview()).toBeNull();
    });

    it('uses coaching style wording and waits to recommend intensity while the score is processing', async () => {
        await initializeComponent();

        settings = { ...settings, coaching_style: 'motivational' };
        component.trainingPlans = [
            {
                ...generatedPlan.training_plan,
                status: 'finished',
                ended_at: '2026-09-02T12:00:00Z',
            },
        ];

        const review = component.getFinishedTrainingPlanReview();

        expect(review?.summary).toContain('Great work');
        expect(review?.summary).toContain('being processed');
        expect(review?.score_difference).toBeNull();
        expect(review?.recommended_intensity).toBeNull();
    });

    it('uses score bands for intensity recommendations and analytical summaries', async () => {
        await initializeComponent();

        settings = {
            ...settings,
            coaching_style: 'analytical',
            training_plan_intensity: 'medium',
        };
        component.trainingPlans = [
            {
                ...generatedPlan.training_plan,
                status: 'finished',
                focus_metric_final_score: 60,
                ended_at: '2026-09-02T12:00:00Z',
            },
        ];

        const review = component.getFinishedTrainingPlanReview();

        expect(review?.summary).toContain('Baseline: 55/100');
        expect(review?.summary).toContain('Difference: +5');
        expect(review?.recommended_intensity).toBe('intense');

        component.trainingPlans[0].focus_metric_final_score = 80;
        expect(
            component.getFinishedTrainingPlanReview()?.recommended_intensity,
        ).toBe('light');
    });

    it('marks the reviewed plan as seen in local state', async () => {
        await initializeComponent();

        component.trainingPlans = [
            {
                ...generatedPlan.training_plan,
                status: 'finished',
                ended_at: '2026-09-02T12:00:00Z',
            },
        ];

        component.markTrainingPlanResultSeenLocally('plan-a');

        expect(component.trainingPlans[0].is_result_seen).toBeTrue();
    });

    it('returns game names in alphabetical order', async () => {
        await initializeComponent();

        component.games = [
            {
                id: 'z',
                name: 'Zulu',
                abbreviation: 'Z',
                is_auto_detected: false,
            },
            {
                id: 'a',
                name: 'Alpha',
                abbreviation: 'A',
                is_auto_detected: false,
            },
        ];

        expect(component.getGameNames()).toEqual(['Alpha', 'Zulu']);
    });

    it('updates game and car-class selections and refreshes feedback', async () => {
        await initializeComponent();

        const feedbackUpdate = spyOn(
            component,
            'updateFeedbacks',
        ).and.resolveTo();
        const preferredClass = spyOn(
            component,
            'getPreferredCarClass',
        ).and.returnValue('Hypercar');

        component.updateSelectedGame('Game B');

        expect(component.selectedGame).toBe('Game B');
        expect(component.selectedCarClass).toBe('Hypercar');
        expect(preferredClass).toHaveBeenCalled();

        component.updateSelectedCarClass('GT3');

        expect(component.selectedCarClass).toBe('GT3');
        expect(feedbackUpdate).toHaveBeenCalledTimes(2);
    });

    it('replaces generated hierarchy entries while preserving unrelated ones', async () => {
        await initializeComponent();

        const unrelatedPlan = {
            ...generatedPlan.training_plan,
            id: 'unrelated-plan',
        };
        const replacedWeek = { ...generatedPlan.weeks[0], name: 'Old week' };
        const unrelatedWeek = {
            ...generatedPlan.weeks[0],
            id: 'unrelated-week',
            training_id: 'unrelated-plan',
        };
        const replacedWorkout = {
            ...generatedPlan.workouts[0],
            name: 'Old workout',
        };
        const unrelatedWorkout = {
            ...generatedPlan.workouts[0],
            id: 'unrelated-workout',
            training_week_id: 'unrelated-week',
        };
        component.trainingPlans = [generatedPlan.training_plan, unrelatedPlan];
        component.trainingWeeks = [replacedWeek, unrelatedWeek];
        component.workouts = [replacedWorkout, unrelatedWorkout];

        await component.generateTrainingPlan('steering_smoothness');

        expect(component.trainingPlans).toEqual([
            unrelatedPlan,
            generatedPlan.training_plan,
        ]);
        expect(component.trainingWeeks).toContain(unrelatedWeek);
        expect(component.trainingWeeks).not.toContain(replacedWeek);
        expect(component.workouts).toContain(unrelatedWorkout);
        expect(component.workouts).not.toContain(replacedWorkout);
    });
});
