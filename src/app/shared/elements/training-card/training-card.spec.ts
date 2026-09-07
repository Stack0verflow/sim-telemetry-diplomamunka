import { ComponentFixture, TestBed } from '@angular/core/testing';

import { TrainingCard } from './training-card';
import { TrainingProgress } from '../../interfaces/TrainingProgress';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';
import { Training as TrainingService } from '../../services/training';
import { TrainingPlanReview } from '../../interfaces/TrainingPlanReview';

describe('TrainingCard', () => {
    let component: TrainingCard;
    let fixture: ComponentFixture<TrainingCard>;
    let trainingService: jasmine.SpyObj<TrainingService>;

    const finishedPlanReview: TrainingPlanReview = {
        plan: {
            id: 'finished-plan',
            user_id: null,
            game_id: 'game-a',
            car_class: 'GT3',
            focus_metric_id: 'steering_smoothness',
            focus_metric_baseline_score: 55,
            focus_metric_final_score: 70,
            is_result_seen: false,
            name: 'Finished Training Plan',
            status: 'finished',
            created_at: '2026-08-01T00:00:00Z',
            ended_at: '2026-08-14T00:00:00Z',
        },
        weeks: [
            {
                id: 'finished-week',
                training_id: 'finished-plan',
                week_number: 1,
                name: 'Week 1: Evaluation',
                status: 'finished',
                scheduled_start_date: '2026-08-01',
                scheduled_end_date: '2026-08-07',
            },
        ],
        workouts: [
            {
                id: 'completed-workout',
                training_week_id: 'finished-week',
                order_number: 1,
                name: 'Completed Workout',
                duration: 30,
                status: 'finished',
            },
            {
                id: 'skipped-workout',
                training_week_id: 'finished-week',
                order_number: 2,
                name: 'Skipped Workout',
                duration: 35,
                status: 'not started',
            },
        ],
        score_difference: 15,
        summary: 'Your score improved by 15 points.',
        current_intensity: 'light',
        recommended_intensity: 'medium',
    };

    beforeEach(async () => {
        const trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        const trackLayoutService = jasmine.createSpyObj<TrackLayoutService>(
            'TrackLayout',
            ['getAllTrackLayouts'],
        );

        trackService.getAllTracks.and.resolveTo([]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([]);
        trainingService = jasmine.createSpyObj<TrainingService>('Training', [
            'getTrainingPlanOptions',
            'markTrainingPlanResultSeen',
        ]);
        trainingService.getTrainingPlanOptions.and.resolveTo([]);
        trainingService.markTrainingPlanResultSeen.and.resolveTo();

        await TestBed.configureTestingModule({
            imports: [TrainingCard],
            providers: [
                { provide: TrackService, useValue: trackService },
                {
                    provide: TrackLayoutService,
                    useValue: trackLayoutService,
                },
                { provide: TrainingService, useValue: trainingService },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(TrainingCard);

        const trainingProgress: TrainingProgress = {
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
            workouts: [],
        };

        fixture.componentRef.setInput('trainingProgress', trainingProgress);

        component = fixture.componentInstance;
        fixture.detectChanges();
        await fixture.whenStable();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });

    it('emits the current plan ID when cancellation is enabled', () => {
        component.showCancelButton = true;
        spyOn(component.cancelPlan, 'emit');

        component.cancelTrainingPlan();

        expect(component.cancelPlan.emit).toHaveBeenCalledWith('plan-a');
    });

    it('renders the finished review hierarchy, scores, and workout result icons', () => {
        fixture.componentRef.setInput('trainingProgress', {
            training_plan: undefined,
            training_week: undefined,
            workouts: [],
        } as never);
        fixture.componentRef.setInput('finishedPlanReview', finishedPlanReview);
        fixture.detectChanges();

        const element = fixture.nativeElement as HTMLElement;
        expect(element.textContent).toContain('Finished Training Plan');
        expect(element.textContent).toContain('2026-08-01 - 2026-08-07');
        expect(element.textContent).toContain('Steering smoothness');
        expect(element.textContent).toContain('+15');
        expect(element.querySelectorAll('mat-icon.finished').length).toBe(1);
        expect(element.querySelectorAll('mat-icon.skipped').length).toBe(1);
    });

    it('marks the review as seen when it is dismissed', async () => {
        component.finishedPlanReview = finishedPlanReview;
        spyOn(component.trainingPlanResultSeen, 'emit');

        await component.acknowledgeTrainingPlanReview(false);

        expect(trainingService.markTrainingPlanResultSeen).toHaveBeenCalledWith(
            'finished-plan',
        );
        expect(component.trainingPlanResultSeen.emit).toHaveBeenCalledWith(
            'finished-plan',
        );
        expect(trainingService.getTrainingPlanOptions).not.toHaveBeenCalled();
    });

    it('loads training options after marking the review as seen for a next plan', async () => {
        component.finishedPlanReview = finishedPlanReview;
        component.gameId = 'game-a';
        component.carClass = 'GT3';

        await component.acknowledgeTrainingPlanReview(true);

        expect(trainingService.markTrainingPlanResultSeen).toHaveBeenCalledWith(
            'finished-plan',
        );
        expect(trainingService.getTrainingPlanOptions).toHaveBeenCalledWith(
            'game-a',
            'GT3',
        );
        expect(component.weaknessOptions).toEqual([]);
    });

    it('keeps the review visible when acknowledgement fails', async () => {
        component.finishedPlanReview = finishedPlanReview;
        trainingService.markTrainingPlanResultSeen.and.rejectWith('failed');
        spyOn(component.trainingPlanResultSeen, 'emit');
        spyOn(console, 'error');

        await component.acknowledgeTrainingPlanReview(false);

        expect(component.finishedPlanReview).toBe(finishedPlanReview);
        expect(component.trainingPlanResultSeen.emit).not.toHaveBeenCalled();
        expect(console.error).toHaveBeenCalled();
    });
});
