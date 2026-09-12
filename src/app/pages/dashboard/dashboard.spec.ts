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
});
