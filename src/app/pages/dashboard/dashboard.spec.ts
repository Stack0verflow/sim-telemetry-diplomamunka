import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Dashboard } from './dashboard';
import { provideRouter } from '@angular/router';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Car as CarService } from '../../shared/services/car';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Session as SessionService } from '../../shared/services/session';
import { Training as TrainingService } from '../../shared/services/training';
import { UnitConversion } from '../../shared/services/unit-conversion';
import { OverallScores } from '../../shared/interfaces/OverallScores';
import { AppInitialization } from '../../shared/services/app-initialization';
import { Car } from '../../shared/interfaces/Car';
import { Game } from '../../shared/interfaces/Game';
import { Lap } from '../../shared/interfaces/Lap';
import { Session } from '../../shared/interfaces/Session';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { TrainingPlan } from '../../shared/interfaces/TrainingPlan';
import { TrainingWeek } from '../../shared/interfaces/TrainingWeek';
import { Workout } from '../../shared/interfaces/Workout';

describe('Dashboard', () => {
    let component: Dashboard;
    let fixture: ComponentFixture<Dashboard>;
    let trainingService: jasmine.SpyObj<TrainingService>;
    let gameService: jasmine.SpyObj<GameService>;
    let carService: jasmine.SpyObj<CarService>;
    let appInitialization: jasmine.SpyObj<AppInitialization>;
    let startupReady: Promise<void>;

    const scores: OverallScores = {
        current_skill_score: 1600,
        previous_skill_score: 1580,
        current_consistency_score: 85,
        previous_consistency_score: 84,
    };

    beforeEach(async () => {
        startupReady = Promise.resolve();
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
        ]);
        carService = jasmine.createSpyObj<CarService>('Car', ['getAllCars']);
        const trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        const layoutService = jasmine.createSpyObj<TrackLayoutService>(
            'TrackLayout',
            ['getAllTrackLayouts'],
        );
        const sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
        ]);
        trainingService = jasmine.createSpyObj<TrainingService>('Training', [
            'getAllTrainingPlans',
            'getAllTrainingWeeks',
            'getAllWorkouts',
            'getOverallScores',
        ]);
        appInitialization = jasmine.createSpyObj<AppInitialization>(
            'AppInitialization',
            ['waitForStartup', 'setStatus', 'finishLoading'],
        );
        appInitialization.waitForStartup.and.callFake(() => startupReady);

        gameService.getAllGames.and.resolveTo([
            {
                id: 'game-a',
                name: 'Game A',
                abbreviation: 'A',
                is_auto_detected: false,
            },
            {
                id: 'game-b',
                name: 'Game B',
                abbreviation: 'B',
                is_auto_detected: false,
            },
        ]);
        carService.getAllCars.and.resolveTo([]);
        trackService.getAllTracks.and.resolveTo([]);
        layoutService.getAllTrackLayouts.and.resolveTo([]);
        sessionService.getAllSessions.and.resolveTo([
            {
                id: 'session-a',
                game_id: 'game-a',
                layout_id: 'layout-a',
                car_id: 'car-a',
                ended_at: '2026-08-14T00:00:00Z',
                started_at: '2026-08-14T00:00:00Z',
                length: 0,
                session_type: 'practice',
                conditions: 'dry',
                average_temperature: 20,
                laps: [],
            },
        ] as never);
        trainingService.getAllTrainingPlans.and.resolveTo([]);
        trainingService.getAllTrainingWeeks.and.resolveTo([]);
        trainingService.getAllWorkouts.and.resolveTo([]);
        trainingService.getOverallScores.and.resolveTo(scores);

        await TestBed.configureTestingModule({
            imports: [Dashboard],
            providers: [
                provideRouter([]),
                {
                    provide: Common,
                    useValue: { formatMsToHoursMinutesAndSeconds: () => '0s' },
                },
                { provide: GameService, useValue: gameService },
                { provide: CarService, useValue: carService },
                { provide: TrackService, useValue: trackService },
                { provide: TrackLayoutService, useValue: layoutService },
                { provide: SessionService, useValue: sessionService },
                { provide: TrainingService, useValue: trainingService },
                {
                    provide: AppInitialization,
                    useValue: appInitialization,
                },
                {
                    provide: UnitConversion,
                    useValue: { convert: () => ({ value: 20, unit: '°C' }) },
                },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(Dashboard);
        component = fixture.componentInstance;
    });

    it('waits for startup tracking before loading Dashboard data', async () => {
        let completeStartup!: () => void;
        startupReady = new Promise<void>((resolve) => {
            completeStartup = resolve;
        });

        fixture.detectChanges();
        await Promise.resolve();

        expect(gameService.getAllGames).not.toHaveBeenCalled();

        completeStartup();
        await fixture.whenStable();

        expect(gameService.getAllGames).toHaveBeenCalled();
        expect(appInitialization.setStatus).toHaveBeenCalledWith(
            'Loading Dashboard…',
        );
    });

    it('keeps successful data and finishes loading when one request fails', async () => {
        const error = new Error('Cars unavailable');
        carService.getAllCars.and.rejectWith(error);
        spyOn(console, 'error');

        fixture.detectChanges();
        await fixture.whenStable();

        expect(component.games.length).toBe(2);
        expect(component.cars).toEqual([]);
        expect(console.error).toHaveBeenCalledWith(
            'Failed to load Dashboard cars:',
            error,
        );
        expect(appInitialization.finishLoading).toHaveBeenCalled();
    });

    it('loads scores for the favorite game on initialization', async () => {
        fixture.detectChanges();
        await fixture.whenStable();

        expect(trainingService.getOverallScores).toHaveBeenCalledWith('game-a');
        expect(component.currentSkillScore).toBe(1600);
        expect(component.currentConsistencyScore).toBe(85);
        expect(appInitialization.finishLoading).toHaveBeenCalled();
    });

    it('finishes loading when overall scores fail', async () => {
        const error = new Error('Scores unavailable');
        trainingService.getOverallScores.and.rejectWith(error);
        spyOn(console, 'error');

        fixture.detectChanges();
        await fixture.whenStable();

        expect(console.error).toHaveBeenCalledWith(
            'Failed to load overall scores:',
            error,
        );
        expect(component.currentSkillScore).toBeNull();
        expect(appInitialization.finishLoading).toHaveBeenCalled();
    });

    it('loads scores for a newly selected game', async () => {
        component.games = [{ id: 'game-b', name: 'Game B' }] as never;

        component.updateSelectedGameForGameStats('Game B');
        await fixture.whenStable();

        expect(trainingService.getOverallScores).toHaveBeenCalledWith('game-b');
    });

    it('clears scores when no valid game is selected', async () => {
        component.currentSkillScore = 1600;
        component.selectedGameForStats = 'Unknown';

        await component.updateOverallScores();

        expect(component.currentSkillScore).toBeNull();
        expect(trainingService.getOverallScores).not.toHaveBeenCalled();
    });

    it('does not apply a stale response from the previous game', async () => {
        component.games = await TestBed.inject(GameService).getAllGames();
        let resolveGameA!: (scores: OverallScores) => void;
        let resolveGameB!: (scores: OverallScores) => void;
        const gameAPromise = new Promise<OverallScores>((resolve) => {
            resolveGameA = resolve;
        });
        const gameBPromise = new Promise<OverallScores>((resolve) => {
            resolveGameB = resolve;
        });
        trainingService.getOverallScores.and.callFake((gameId) =>
            gameId === 'game-a' ? gameAPromise : gameBPromise,
        );

        component.selectedGameForStats = 'Game A';
        const firstRequest = component.updateOverallScores();
        component.selectedGameForStats = 'Game B';
        const secondRequest = component.updateOverallScores();

        resolveGameB(scores);
        await secondRequest;
        resolveGameA({
            current_skill_score: 999,
            previous_skill_score: 999,
            current_consistency_score: 10,
            previous_consistency_score: 10,
        });
        await firstRequest;

        expect(component.currentSkillScore).toBe(1600);
        expect(component.currentConsistencyScore).toBe(85);
    });

    it('returns installed-game, latest-session and aggregate summaries', () => {
        const validLap = {
            id: 'valid-lap',
            lap_time: 90000,
            is_valid: true,
        } as Lap;
        const invalidLap = {
            id: 'invalid-lap',
            lap_time: 95000,
            is_valid: false,
        } as Lap;
        const installedGame = {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'A',
            location: 'C:/Games/GameA',
            is_auto_detected: true,
        } as Game;
        const otherGame = {
            id: 'game-b',
            name: 'Game B',
            abbreviation: 'B',
            is_auto_detected: false,
        } as Game;
        const car = { id: 'car-a', name: 'Car A', class: 'GT3' } as Car;
        const track = {
            id: 'track-a',
            name: 'Track A',
            abbreviation: 'TA',
            is_clockwise: true,
        } as Track;
        const layout = {
            id: 'layout-a',
            track_id: track.id,
            name: 'GP',
            length: 5000,
            turns: 12,
        } as TrackLayout;
        const latestSession = {
            id: 'session-a',
            game_id: installedGame.id,
            car_id: car.id,
            layout_id: layout.id,
            session_type: 'race',
            conditions: 'wet',
            length: 3600000,
            average_temperature: 20,
            laps: [validLap, invalidLap],
        } as Session;
        const previousSession = {
            ...latestSession,
            id: 'session-b',
            length: 1800000,
            laps: [validLap],
        } as Session;

        component.games = [installedGame, otherGame];
        component.cars = [car];
        component.tracks = [track];
        component.trackLayouts = [layout];
        component.sessions = [latestSession, previousSession];

        expect(component.getInstalledGames()).toEqual([installedGame]);
        expect(component.getGameAbbreviation()).toBe('A');
        expect(component.getGameAbbreviation('missing')).toBe('Unknown');
        expect(component.getCarName()).toBe('Car A');
        expect(component.getCarName('missing')).toBe('Unknown');
        expect(component.getTrackNameByLayout()).toBe('Track A');
        expect(component.getTrackNameByLayout('missing')).toBe('Unknown');
        expect(component.getTrackNameBySession(latestSession.id)).toBe(
            'Track A',
        );
        expect(component.getTrackNameBySession('missing')).toBe('Unknown');
        expect(component.getCarNameBySession(latestSession.id)).toBe('Car A');
        expect(component.getCarNameBySession('missing')).toBe('Unknown');
        expect(component.getSessionTotalLapCount()).toBe(2);
        expect(component.getSessionType()).toBe('race');
        expect(component.getSessionLength()).toBe('0s');
        expect(component.getSessionConditions()).toBe('wet');
        expect(component.getSessionTemperature()).toContain('20.0');
        expect(component.getTotalLapCount()).toBe(3);
        expect(component.getValidLapCount()).toBe(2);
        expect(component.getTotalGameTime()).toBe('0s');
    });

    it('finds favorite games, sorted names and the best recent lap', () => {
        const gameA = {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'A',
            is_auto_detected: false,
        } as Game;
        const gameB = {
            id: 'game-b',
            name: 'Game B',
            abbreviation: 'B',
            is_auto_detected: false,
        } as Game;
        const fastLap = {
            id: 'fast',
            lap_time: 88000,
            is_valid: true,
        } as Lap;
        const slowLap = {
            id: 'slow',
            lap_time: 92000,
            is_valid: true,
        } as Lap;
        const oldLap = {
            id: 'old',
            lap_time: 85000,
            is_valid: true,
        } as Lap;
        const recentDate = new Date().toISOString();
        const oldDate = new Date(
            Date.now() - 8 * 24 * 60 * 60 * 1000,
        ).toISOString();

        component.games = [gameB, gameA];
        component.sessions = [
            {
                id: 'a-1',
                game_id: gameA.id,
                ended_at: recentDate,
                laps: [slowLap, fastLap],
            },
            {
                id: 'a-2',
                game_id: gameA.id,
                ended_at: oldDate,
                laps: [oldLap],
            },
            {
                id: 'b-1',
                game_id: gameB.id,
                ended_at: recentDate,
                laps: [oldLap],
            },
        ] as Session[];

        expect(component.getFavoriteGame()).toBe('A (2 Sessions)');
        expect(component.getFavoriteGame(false)).toBe('Game A');
        expect(component.getGameNames()).toEqual(['Game A', 'Game B']);

        component.selectedGameForStats = gameA.name;

        expect(component.getBestLapThisWeek()).toBe(fastLap);

        const updateScores = spyOn(
            component,
            'updateOverallScores',
        ).and.resolveTo();
        component.updateSelectedGameForGameStats(gameB.name);

        expect(component.selectedGameForStats).toBe(gameB.name);
        expect(updateScores).toHaveBeenCalled();

        spyOn(component, 'getPreferredCarClass').and.returnValue('GT3');
        component.updateSelectedGameForTraining(gameA.name);

        expect(component.selectedGameForTraining).toBe(gameA.name);
        expect(component.selectedCarClassForTraining).toBe('GT3');

        component.sessions = [];

        expect(component.getFavoriteGame()).toBe('-');
    });

    it('selects current training progress and orders weeks and workouts', () => {
        const game = {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'ACC',
            is_auto_detected: false,
        } as Game;
        const activePlan = {
            id: 'plan-active',
            game_id: game.id,
            car_class: 'GT3',
            status: 'in progress',
        } as TrainingPlan;
        const ignoredPlan = {
            id: 'plan-ignored',
            game_id: game.id,
            car_class: 'GT4',
            status: 'finished',
        } as TrainingPlan;
        const futureWeek = {
            id: 'week-2',
            training_id: activePlan.id,
            week_number: 2,
            status: 'not started',
        } as TrainingWeek;
        const currentWeek = {
            id: 'week-1',
            training_id: activePlan.id,
            week_number: 1,
            status: 'in progress',
        } as TrainingWeek;
        const secondWorkout = {
            id: 'workout-2',
            training_week_id: currentWeek.id,
            order_number: 2,
            status: 'not started',
        } as Workout;
        const firstWorkout = {
            id: 'workout-1',
            training_week_id: currentWeek.id,
            order_number: 1,
            status: 'not started',
        } as Workout;

        component.games = [game];
        component.selectedGameForTraining = game.name;
        component.selectedCarClassForTraining = 'GT3';
        component.trainingPlans = [ignoredPlan, activePlan];
        component.trainingWeeks = [futureWeek, currentWeek];
        component.workouts = [secondWorkout, firstWorkout];

        expect(component.getSelectedGameIdForTraining()).toBe(game.id);
        expect(component.getCarClassOptions()).toEqual(['GT2', 'GT3', 'GT4']);
        expect(component.getCurrentTrainingProgress()).toEqual({
            training_plan: activePlan,
            training_week: currentWeek,
            workouts: [firstWorkout, secondWorkout],
        });

        component.updateSelectedCarClass('GT4');
        expect(component.selectedCarClassForTraining).toBe('GT4');
        component.selectedGameForTraining = 'Missing';
        expect(component.getSelectedGameIdForTraining()).toBeUndefined();
        expect(component.getCarClassOptions()).toEqual([]);
    });

    it('prefers the most frequently used supported car class', () => {
        const game = {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'ACC',
            is_auto_detected: false,
        } as Game;
        component.games = [game];
        component.cars = [
            { id: 'gt2', name: 'GT2 car', class: 'GT2' },
            { id: 'gt3', name: 'GT3 car', class: 'GT3' },
            { id: 'unsupported', name: 'Cup car', class: 'Cup' },
        ];
        component.sessions = [
            { game_id: game.id, car_id: 'gt3' },
            { game_id: game.id, car_id: 'gt3' },
            { game_id: game.id, car_id: 'gt2' },
            { game_id: game.id, car_id: 'unsupported' },
            { game_id: 'other-game', car_id: 'gt2' },
        ] as Session[];
        component.selectedGameForTraining = game.name;

        expect(component.getPreferredCarClass()).toBe('GT3');

        component.sessions = [];
        expect(component.getPreferredCarClass()).toBe('GT2');

        component.selectedGameForTraining = 'Missing';
        expect(component.getPreferredCarClass()).toBe('-');
    });

    it('logs initialization failures and always releases the loading screen', async () => {
        const error = new Error('startup failed');
        appInitialization.waitForStartup.and.rejectWith(error);
        spyOn(console, 'error');

        await component.ngOnInit();

        expect(console.error).toHaveBeenCalledWith(
            'Failed to initialize Dashboard:',
            error,
        );
        expect(appInitialization.finishLoading).toHaveBeenCalled();
    });
});
