import { Car } from '../../shared/interfaces/Car';
import { Game } from '../../shared/interfaces/Game';
import { Session } from '../../shared/interfaces/Session';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Car as CarService } from '../../shared/services/car';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Sessions } from './sessions';

describe('Sessions', () => {
    let gameService: jasmine.SpyObj<GameService>;
    let carService: jasmine.SpyObj<CarService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let sessionService: jasmine.SpyObj<SessionService>;

    const games: Game[] = [
        {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'GA',
            is_auto_detected: false,
        },
        {
            id: 'game-unused',
            name: 'Unused Game',
            abbreviation: 'UG',
            is_auto_detected: false,
        },
    ];
    const cars: Car[] = [
        {
            id: 'car-a',
            name: 'Car A',
            class: 'GT3',
        },
        {
            id: 'car-b',
            name: 'Car B',
            class: 'GT4',
        },
        {
            id: 'car-unused',
            name: 'Unused Car',
            class: 'GT3',
        },
    ];
    const tracks: Track[] = [
        {
            id: 'track-a',
            name: 'Track A',
            abbreviation: 'TA',
            is_clockwise: true,
        },
        {
            id: 'track-unused',
            name: 'Unused Track',
            abbreviation: 'UT',
            is_clockwise: true,
        },
    ];
    const layouts: TrackLayout[] = [
        {
            id: 'layout-a',
            track_id: 'track-a',
            name: 'Main',
            length: 4000,
            turns: 10,
        },
        {
            id: 'layout-unused',
            track_id: 'track-unused',
            name: 'Other',
            length: 3000,
            turns: 8,
        },
    ];

    /**
     * Creates a new `Session` object with the specified parameters.
     * @param id The ID of the session.
     * @param carId The ID of the car associated with the session (default is 'car-a').
     * @param conditions The track conditions for the session (default is 'dry').
     * @returns A `Session` object.
     */
    function makeSession(
        id: string,
        carId = 'car-a',
        conditions = 'dry',
    ): Session {
        return {
            id,
            game_id: 'game-a',
            layout_id: 'layout-a',
            car_id: carId,
            conditions,
            ended_at:
                id === 'newer'
                    ? '2026-09-13T10:00:00Z'
                    : '2026-09-12T10:00:00Z',
            laps: [],
        } as unknown as Session;
    }

    /**
     * Creates a new `Sessions` component instance.
     * @returns A `Sessions` component instance.
     */
    function createComponent(): Sessions {
        return new Sessions(
            gameService,
            carService,
            trackService,
            trackLayoutService,
            sessionService,
        );
    }

    beforeEach(() => {
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
        ]);
        carService = jasmine.createSpyObj<CarService>('Car', ['getAllCars']);
        trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        trackLayoutService = jasmine.createSpyObj<TrackLayoutService>(
            'TrackLayout',
            ['getAllTrackLayouts'],
        );
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
        ]);

        gameService.getAllGames.and.resolveTo(games);
        carService.getAllCars.and.resolveTo(cars);
        trackService.getAllTracks.and.resolveTo(tracks);
        trackLayoutService.getAllTrackLayouts.and.resolveTo(layouts);
        sessionService.getAllSessions.and.resolveTo([
            makeSession('older'),
            makeSession('newer', 'car-b', 'wet'),
        ]);
    });

    it('starts loading on initialization', () => {
        const component = createComponent();

        spyOn(component, 'loadInitialData').and.resolveTo();
        component.ngOnInit();

        expect(component.loadInitialData).toHaveBeenCalled();
    });

    it('loads reference data and sorts sessions newest first', async () => {
        const component = createComponent();
        await component.loadInitialData();

        expect(component.games).toBe(games);
        expect(component.cars).toBe(cars);
        expect(component.tracks).toBe(tracks);
        expect(component.trackLayouts).toBe(layouts);
        expect(component.sessions.map((item) => item.id)).toEqual([
            'newer',
            'older',
        ]);
    });

    it('lists only distinct games, tracks, cars and conditions in sessions', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;
        component.sessions = [
            makeSession('one'),
            makeSession('two'),
            makeSession('three', 'car-b', 'wet'),
        ];

        expect(component.getGameNames()).toEqual(['Game A']);
        expect(component.getTrackNames()).toEqual(['Track A']);
        expect(component.getCarNames()).toEqual(['Car A', 'Car B']);
        expect(component.getConditionNames()).toEqual(['dry', 'wet']);
    });

    it('updates every selected filter', () => {
        const component = createComponent();

        component.updateSelectedGame('Game A');
        component.updateSelectedTrack('Track A');
        component.updateSelectedCar('Car A');
        component.updateSelectedConditions('dry');

        expect(component.selectedGame).toBe('Game A');
        expect(component.selectedTrack).toBe('Track A');
        expect(component.selectedCar).toBe('Car A');
        expect(component.selectedConditions).toBe('dry');
    });

    it('filters sessions by each selected field', () => {
        const component = createComponent();

        const matching = makeSession('matching');
        const otherGame = {
            ...makeSession('other-game'),
            game_id: 'game-unused',
        };
        const otherTrack = {
            ...makeSession('other-track'),
            layout_id: 'layout-unused',
        };
        const otherCar = makeSession('other-car', 'car-b');
        const otherConditions = makeSession('other-conditions', 'car-a', 'wet');

        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;
        component.sessions = [
            matching,
            otherGame,
            otherTrack,
            otherCar,
            otherConditions,
        ];

        expect(component.getSessions()).toEqual(component.sessions);

        component.selectedGame = 'Game A';
        expect(component.getSessions()).not.toContain(otherGame);

        component.selectedTrack = 'Track A';
        expect(component.getSessions()).not.toContain(otherTrack);

        component.selectedCar = 'Car A';
        expect(component.getSessions()).not.toContain(otherCar);

        component.selectedConditions = 'dry';
        expect(component.getSessions()).toEqual([matching]);

        component.selectedGame = 'All';
        component.selectedTrack = 'All';
        component.selectedCar = 'All';
        component.selectedConditions = 'All';

        expect(component.getSessions()).toEqual(component.sessions);
    });

    it('returns no matches for unknown filter values', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;
        component.sessions = [makeSession('one')];

        component.selectedGame = 'Missing Game';
        expect(component.getSessions()).toEqual([]);

        component.selectedGame = '';
        component.selectedTrack = 'Missing Track';
        expect(component.getSessions()).toEqual([]);

        component.selectedTrack = '';
        component.selectedCar = 'Missing Car';
        expect(component.getSessions()).toEqual([]);
    });

    it('resolves related display names and their fallbacks', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;

        expect(component.getGameAbbreviationById('game-a')).toBe('GA');
        expect(component.getGameAbbreviationById('missing')).toBe('');
        expect(component.getTrackAbbreviationByLayoutId('layout-a')).toBe('TA');
        expect(component.getTrackAbbreviationByLayoutId('missing')).toBe('');
        expect(component.getCarName('car-a')).toBe('Car A');
        expect(component.getCarName('missing')).toBe('');
    });
});
