import { SimpleChanges } from '@angular/core';
import { MatDialog } from '@angular/material/dialog';
import { of } from 'rxjs';

import { TrainingCard } from './training-card';
import { Track } from '../../interfaces/Track';
import { TrackLayout } from '../../interfaces/TrackLayout';
import { TrainingPlanReview } from '../../interfaces/TrainingPlanReview';
import { TrainingProgress } from '../../interfaces/TrainingProgress';
import { Workout } from '../../interfaces/Workout';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';
import { Training } from '../../services/training';

describe('TrainingCard', () => {
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let trainingService: jasmine.SpyObj<Training>;
    let dialog: jasmine.SpyObj<MatDialog>;

    const track: Track = {
        id: 'track-a',
        name: 'Track A',
        abbreviation: 'TA',
        is_clockwise: true,
    };
    const layout: TrackLayout = {
        id: 'layout-a',
        track_id: track.id,
        name: 'Main',
        length: 4000,
        turns: 10,
    };

    /**
     * Creates a `Workout` instance with the specified parameters.
     * @param id The ID of the workout.
     * @param status The status of the workout (defaults to 'not started').
     * @returns A new `Workout` instance with the specified ID and status.
     */
    function makeWorkout(
        id: string,
        status: Workout['status'] = 'not started',
    ): Workout {
        return {
            id,
            training_week_id: 'week-a',
            order_number: Number(id.at(-1)) || 1,
            name: `Workout ${id}`,
            duration: 30,
            status,
            layout_id: layout.id,
        };
    }

    /**
     * Creates a `TrainingProgress` instance with default values.
     * @returns A new `TrainingProgress` instance.
     */
    function makeTrainingProgress(): TrainingProgress {
        return {
            training_plan: {
                id: 'plan-a',
                user_id: null,
                game_id: 'game-a',
                car_class: 'GT3',
                focus_metric_id: 'steering_smoothness',
                focus_metric_baseline_score: 55,
                focus_metric_final_score: null,
                is_result_seen: false,
                name: 'Test Plan',
                status: 'in progress',
                created_at: '2026-08-14T00:00:00Z',
            },
            training_week: {
                id: 'week-a',
                training_id: 'plan-a',
                week_number: 1,
                name: 'Fundamentals',
                status: 'in progress',
                scheduled_start_date: '2026-08-14',
                scheduled_end_date: '2026-08-20',
            },
            workouts: [
                makeWorkout('workout-1', 'finished'),
                makeWorkout('workout-2'),
            ],
        };
    }

    /**
     * Creates a `TrainingPlanReview` instance with the specified score difference.
     * @param scoreDifference The score difference for the training plan review (defaults to 15).
     * @returns A new `TrainingPlanReview` instance with the specified score difference.
     */
    function makeTrainingPlanReview(
        scoreDifference: number | null = 15,
    ): TrainingPlanReview {
        const currentProgress = makeTrainingProgress();

        return {
            plan: {
                ...currentProgress.training_plan,
                id: 'finished-plan',
                status: 'finished',
            },
            weeks: [currentProgress.training_week],
            workouts: [
                makeWorkout('workout-1', 'finished'),
                { ...makeWorkout('workout-2'), training_week_id: 'other-week' },
            ],
            score_difference: scoreDifference,
            summary: 'Improved',
            current_intensity: 'light',
            recommended_intensity: 'medium',
        };
    }

    /**
     * Creates a `TrainingCard` component instance with default dependencies and training progress.
     * @returns A new `TrainingCard` component instance.
     */
    function createComponent(): TrainingCard {
        const component = new TrainingCard(
            trackService,
            trackLayoutService,
            trainingService,
            dialog,
        );
        component.trainingProgress = makeTrainingProgress();

        return component;
    }

    beforeEach(() => {
        trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        trackLayoutService = jasmine.createSpyObj<TrackLayoutService>(
            'TrackLayout',
            ['getAllTrackLayouts'],
        );
        trainingService = jasmine.createSpyObj<Training>('Training', [
            'getTrainingPlanOptions',
            'markTrainingPlanResultSeen',
        ]);
        dialog = jasmine.createSpyObj<MatDialog>('MatDialog', ['open']);

        trackService.getAllTracks.and.resolveTo([track]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([layout]);
        trainingService.getTrainingPlanOptions.and.resolveTo([
            { id: 'weakness-a', title: 'Weakness A', description: 'Practice' },
        ]);
        trainingService.markTrainingPlanResultSeen.and.resolveTo();
    });

    it('starts loading and stores track reference data', async () => {
        const component = createComponent();

        const load = spyOn(component, 'loadInitialData').and.resolveTo();

        component.ngOnInit();
        expect(load).toHaveBeenCalled();

        load.and.callThrough();
        await component.loadInitialData();

        expect(component.tracks).toEqual([track]);
        expect(component.trackLayouts).toEqual([layout]);
    });

    it('maps enhancement states to the three user-facing badges', () => {
        const component = createComponent();

        expect(component.getAiEnhancementLabel()).toBe('Standard');
        component.aiEnhancementStatus = 'pending';
        expect(component.getAiEnhancementLabel()).toBe('Personalizing…');
        component.aiEnhancementStatus = 'completed';
        expect(component.getAiEnhancementLabel()).toBe('AI enhanced');
        component.aiEnhancementStatus = 'failed';
        expect(component.getAiEnhancementLabel()).toBe('Standard');
    });

    it('clears generated options when game or car class inputs change', () => {
        const component = createComponent();
        component.weaknessOptions = [];
        component.selectedWeaknessId = 'weakness-a';

        component.ngOnChanges({ gameId: {} as never } as SimpleChanges);
        expect(component.trainingOptionsRequestId).toBe(1);
        expect(component.weaknessOptions).toBeNull();
        expect(component.selectedWeaknessId).toBeNull();

        component.weaknessOptions = [];
        component.ngOnChanges({ unrelated: {} as never } as SimpleChanges);
        expect(component.weaknessOptions).toEqual([]);
    });

    it('loads training options for the selected game and class', async () => {
        const component = createComponent();
        component.gameId = 'game-a';
        component.carClass = 'GT3';

        await component.createTrainingPlanOptions();

        expect(trainingService.getTrainingPlanOptions).toHaveBeenCalledWith(
            'game-a',
            'GT3',
        );
        expect(component.weaknessOptions?.[0].id).toBe('weakness-a');
        expect(component.selectedWeaknessId).toBeNull();
    });

    it('does not request options without both selectors', async () => {
        const component = createComponent();
        await component.createTrainingPlanOptions();
        component.gameId = 'game-a';
        await component.createTrainingPlanOptions();

        expect(trainingService.getTrainingPlanOptions).not.toHaveBeenCalled();
    });

    it('ignores stale option results and stale errors', async () => {
        const component = createComponent();
        component.gameId = 'game-a';
        component.carClass = 'GT3';

        let resolveOptions!: (value: never[]) => void;
        trainingService.getTrainingPlanOptions.and.returnValue(
            new Promise((resolve) => {
                resolveOptions = resolve;
            }),
        );

        const request = component.createTrainingPlanOptions();
        component.trainingOptionsRequestId++;
        resolveOptions([]);

        await request;
        expect(component.weaknessOptions).toBeNull();

        let rejectOptions!: (reason: unknown) => void;
        trainingService.getTrainingPlanOptions.and.returnValue(
            new Promise((_, reject) => {
                rejectOptions = reject;
            }),
        );

        const error = component.createTrainingPlanOptions();
        component.trainingOptionsRequestId++;
        const consoleError = spyOn(console, 'error');
        rejectOptions('stale');

        await error;
        expect(consoleError).not.toHaveBeenCalled();
    });

    it('reports an option-loading error for the current request', async () => {
        const component = createComponent();
        component.gameId = 'game-a';
        component.carClass = 'GT3';

        trainingService.getTrainingPlanOptions.and.rejectWith('failed');
        const consoleError = spyOn(console, 'error');

        await component.createTrainingPlanOptions();

        expect(consoleError).toHaveBeenCalledWith(
            'Failed to load training plan options:',
            'failed',
        );
    });

    it('selects and confirms a weakness only when one is selected', () => {
        const component = createComponent();

        const emit = spyOn(component.generatePlan, 'emit');

        component.confirmTrainingPlan();
        expect(emit).not.toHaveBeenCalled();

        component.selectWeakness('weakness-a');
        component.confirmTrainingPlan();
        expect(emit).toHaveBeenCalledWith('weakness-a');
    });

    it('formats review workouts, metric title and score difference', () => {
        const component = createComponent();
        component.finishedPlanReview = makeTrainingPlanReview();

        expect(component.getReviewWorkoutsForWeek('week-a').length).toBe(1);
        expect(component.getReviewMetricTitle()).toBe('Steering smoothness');
        expect(component.getReviewScoreDifference()).toBe('+15');

        component.finishedPlanReview.score_difference = -2;
        expect(component.getReviewScoreDifference()).toBe('-2');

        component.finishedPlanReview.score_difference = null;
        expect(component.getReviewScoreDifference()).toBe('');

        component.finishedPlanReview = null;
        expect(component.getReviewWorkoutsForWeek('week-a')).toEqual([]);
        expect(component.getReviewMetricTitle()).toBe('');
        expect(component.getReviewScoreDifference()).toBe('');
    });

    it('acknowledges reviews and optionally loads options for a next plan', async () => {
        const component = createComponent();
        component.finishedPlanReview = makeTrainingPlanReview();
        component.gameId = 'game-a';
        component.carClass = 'GT3';

        const emit = spyOn(component.trainingPlanResultSeen, 'emit');
        const createOptions = spyOn(
            component,
            'createTrainingPlanOptions',
        ).and.resolveTo();

        await component.acknowledgeTrainingPlanReview(false);
        expect(emit).toHaveBeenCalledWith('finished-plan');
        expect(createOptions).not.toHaveBeenCalled();

        await component.acknowledgeTrainingPlanReview(true);
        expect(createOptions).toHaveBeenCalled();
    });

    it('ignores missing reviews and reports acknowledgement failures', async () => {
        const component = createComponent();

        const emit = spyOn(component.trainingPlanResultSeen, 'emit');

        await component.acknowledgeTrainingPlanReview(false);
        expect(
            trainingService.markTrainingPlanResultSeen,
        ).not.toHaveBeenCalled();

        component.finishedPlanReview = makeTrainingPlanReview();
        trainingService.markTrainingPlanResultSeen.and.rejectWith('failed');
        const consoleError = spyOn(console, 'error');

        await component.acknowledgeTrainingPlanReview(false);
        expect(emit).not.toHaveBeenCalled();
        expect(consoleError).toHaveBeenCalled();
    });

    it('calculates completed work, progress and the next workout', () => {
        const component = createComponent();

        expect(component.getCompletedWorkoutsCount()).toBe(1);
        expect(component.getProgressBarValue()).toBe(50);
        expect(component.getNextWorkout()?.id).toBe('workout-2');

        component.trainingProgress!.workouts[1].status = 'finished';
        expect(component.getNextWorkout()).toBeNull();
    });

    it('resolves the next workout track name and its fallback', () => {
        const component = createComponent();
        component.tracks = [track];
        component.trackLayouts = [layout];

        expect(component.getTrackNameForWorkout()).toBe('Track A');

        component.trackLayouts = [];
        expect(component.getTrackNameForWorkout()).toBe('');
    });

    it('emits cancellation only when cancellation is enabled', () => {
        const component = createComponent();

        const emit = spyOn(component.cancelPlan, 'emit');

        component.cancelTrainingPlan();
        expect(emit).not.toHaveBeenCalled();

        component.showCancelButton = true;
        component.cancelTrainingPlan();
        expect(emit).toHaveBeenCalledWith('plan-a');
    });

    it('opens and configures the cancellation confirmation dialog', () => {
        const component = createComponent();
        component.openCancelTrainingPlanDialog();

        expect(dialog.open).not.toHaveBeenCalled();

        const setInput = jasmine.createSpy('setInput');
        dialog.open.and.returnValue({
            componentRef: { setInput },
            afterClosed: () => of(true),
        } as never);
        component.showCancelButton = true;
        spyOn(component, 'cancelTrainingPlan');

        component.openCancelTrainingPlanDialog();

        expect(dialog.open).toHaveBeenCalled();
        expect(setInput).toHaveBeenCalledWith('title', 'Cancel training plan');
        expect(setInput).toHaveBeenCalledWith(
            'description',
            'Are you sure you want to cancel the training plan? This action cannot be reversed later.',
        );
        expect(component.cancelTrainingPlan).toHaveBeenCalled();
    });

    it('leaves the plan active when cancellation is not confirmed', () => {
        const component = createComponent();

        dialog.open.and.returnValue({
            componentRef: null,
            afterClosed: () => of(false),
        } as never);
        component.showCancelButton = true;
        spyOn(component, 'cancelTrainingPlan');

        component.openCancelTrainingPlanDialog();

        expect(component.cancelTrainingPlan).not.toHaveBeenCalled();
    });
});
