import { ChallengeCard } from './challenge-card';
import { ChallengeType, DailyChallenge } from '../../interfaces/DailyChallenge';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';
import { Track } from '../../interfaces/Track';
import { TrackLayout } from '../../interfaces/TrackLayout';

describe('ChallengeCard', () => {
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;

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
     * Creates a new `DailyChallenge` object for testing purposes.
     * @param currentValue The current progress value of the challenge.
     * @returns A new `DailyChallenge` object with the specified current progress value.
     */
    function makeDailyChallenge(currentValue = 5): DailyChallenge {
        return {
            id: 'challenge-a',
            name: 'Complete 10 laps',
            description: 'Complete ten laps in one session.',
            challenge_type: ChallengeType.lap,
            target_value: 10,
            current_value: currentValue,
            layout_id: layout.id,
        };
    }

    /**
     * Creates a new `ChallengeCard` component instance.
     * @returns A new `ChallengeCard` component instance with a default challenge assigned.
     */
    function createComponent(): ChallengeCard {
        const component = new ChallengeCard(trackService, trackLayoutService);
        component.challenge = makeDailyChallenge();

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

        trackService.getAllTracks.and.resolveTo([track]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([layout]);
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

    it('calculates exact and rounded progress', () => {
        const component = createComponent();
        component.challenge.current_value = 1;
        component.challenge.target_value = 3;

        expect(component.getProgressBarValue()).toBeCloseTo(33.333);
        expect(component.getProgressBarValue(true)).toBe(33);
    });

    it('resolves the challenge track or returns Unknown', () => {
        const component = createComponent();
        component.tracks = [track];
        component.trackLayouts = [layout];

        expect(component.getTrackName()).toBe('Track A');

        component.trackLayouts = [];
        expect(component.getTrackName()).toBe('Unknown');

        component.trackLayouts = [layout];
        component.tracks = [];
        expect(component.getTrackName()).toBe('Unknown');
    });

    it('reports completion only at exactly one hundred percent', () => {
        const component = createComponent();

        component.challenge = makeDailyChallenge(9);
        expect(component.isChallengeComplete()).toBeFalse();

        component.challenge = makeDailyChallenge(10);
        expect(component.isChallengeComplete()).toBeTrue();

        component.challenge = makeDailyChallenge(11);
        expect(component.isChallengeComplete()).toBeFalse();
    });
});
