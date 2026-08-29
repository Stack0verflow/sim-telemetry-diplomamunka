import { ComponentFixture, TestBed } from '@angular/core/testing';

import { ChallengeCard } from './challenge-card';
import { ChallengeType, DailyChallenge } from '../../interfaces/DailyChallenge';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';

describe('ChallengeCard', () => {
    let component: ChallengeCard;
    let fixture: ComponentFixture<ChallengeCard>;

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
            imports: [ChallengeCard],
            providers: [
                { provide: TrackService, useValue: trackService },
                {
                    provide: TrackLayoutService,
                    useValue: trackLayoutService,
                },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(ChallengeCard);

        const challenge: DailyChallenge = {
            id: 'challenge-a',
            name: 'Complete 10 laps',
            description: 'Complete ten laps in one session.',
            challenge_type: ChallengeType.lap,
            target_value: 10,
            current_value: 5,
        };

        fixture.componentRef.setInput('challenge', challenge);

        component = fixture.componentInstance;
        fixture.detectChanges();
        await fixture.whenStable();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
