import { ComponentFixture, TestBed } from '@angular/core/testing';

import { TrainingCard } from './training-card';
import { TrainingProgress } from '../../interfaces/TrainingProgress';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';
import { Training as TrainingService } from '../../services/training';

describe('TrainingCard', () => {
    let component: TrainingCard;
    let fixture: ComponentFixture<TrainingCard>;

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
        const trainingService = jasmine.createSpyObj<TrainingService>(
            'Training',
            ['getTrainingPlanOptions'],
        );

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
});
