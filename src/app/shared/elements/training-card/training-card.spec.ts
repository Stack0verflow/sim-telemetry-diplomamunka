import { ComponentFixture, TestBed } from '@angular/core/testing';

import { TrainingCard } from './training-card';
import { TrainingProgress } from '../../interfaces/TrainingProgress';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';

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

        await TestBed.configureTestingModule({
            imports: [TrainingCard],
            providers: [
                { provide: TrackService, useValue: trackService },
                {
                    provide: TrackLayoutService,
                    useValue: trackLayoutService,
                },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(TrainingCard);

        const trainingProgress: TrainingProgress = {
            training_plan: {
                id: 'plan-a',
                user_id: null,
                game_id: 'game-a',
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
});
