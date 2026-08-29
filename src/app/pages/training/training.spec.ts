import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Training } from './training';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Training as TrainingService } from '../../shared/services/training';
import { Common } from '../../shared/services/common';
import { AnalysisFeedbackGroup } from '../../shared/interfaces/AnalysisFeedback';
import { User } from '../../shared/services/user';
import {
    DEFAULT_USER_SETTINGS,
    UserSettings,
} from '../../shared/interfaces/User';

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

    beforeEach(async () => {
        const gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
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
        ]);
        settings = { ...DEFAULT_USER_SETTINGS };
        const userService = jasmine.createSpyObj<User>('User', ['getSettings']);
        userService.getSettings.and.callFake(() => settings);

        gameService.getAllGames.and.resolveTo([
            {
                id: 'game-a',
                name: 'Game A',
                abbreviation: 'A',
                location: undefined,
                is_auto_detected: false,
                version: undefined,
            },
            {
                id: 'game-b',
                name: 'Game B',
                abbreviation: 'B',
                location: undefined,
                is_auto_detected: false,
                version: undefined,
            },
        ]);
        sessionService.getAllSessions.and.resolveTo([
            { game_id: 'game-a' },
            { game_id: 'game-a' },
            { game_id: 'game-b' },
        ] as never);
        trainingService.getAllTrainingPlans.and.resolveTo([]);
        trainingService.getAllTrainingWeeks.and.resolveTo([]);
        trainingService.getAllWorkouts.and.resolveTo([]);
        trainingService.getAllDailyChallenges.and.resolveTo([]);
        trainingService.getOverallFeedbacks.and.resolveTo(emptyFeedback);

        await TestBed.configureTestingModule({
            imports: [Training],
            providers: [
                { provide: GameService, useValue: gameService },
                { provide: SessionService, useValue: sessionService },
                { provide: TrainingService, useValue: trainingService },
                { provide: Common, useValue: {} },
                { provide: User, useValue: userService },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(Training);
        component = fixture.componentInstance;
    });

    it('loads feedback for the favorite game on initialization', async () => {
        fixture.detectChanges();
        await fixture.whenStable();

        expect(component.selectedGame).toBe('Game A');
        expect(trainingService.getOverallFeedbacks).toHaveBeenCalledWith(
            'game-a',
            'balanced',
        );
    });

    it('loads feedback using the saved brief detail level', async () => {
        settings.feedback_detail_level = 'brief';
        fixture = TestBed.createComponent(Training);
        component = fixture.componentInstance;

        fixture.detectChanges();
        await fixture.whenStable();

        expect(trainingService.getOverallFeedbacks).toHaveBeenCalledWith(
            'game-a',
            'brief',
        );
    });

    it('loads feedback using the saved detailed detail level', async () => {
        settings.feedback_detail_level = 'detailed';
        fixture = TestBed.createComponent(Training);
        component = fixture.componentInstance;

        fixture.detectChanges();
        await fixture.whenStable();

        expect(trainingService.getOverallFeedbacks).toHaveBeenCalledWith(
            'game-a',
            'detailed',
        );
    });

    it('passes the newly selected game ID', async () => {
        component.games = await TestBed.inject(GameService).getAllGames();

        component.updateSelectedGame('Game B');
        await fixture.whenStable();

        expect(trainingService.getOverallFeedbacks).toHaveBeenCalledWith(
            'game-b',
            'balanced',
        );
    });

    it('clears feedback when no valid game is selected', async () => {
        component.games = await TestBed.inject(GameService).getAllGames();
        component.strengthFeedbacks = [{ message: 'old' } as never];
        component.weaknessFeedbacks = [{ message: 'old' } as never];
        component.tipsFeedbacks = [{ message: 'old' } as never];

        component.updateSelectedGame('-');
        await fixture.whenStable();

        expect(component.strengthFeedbacks).toEqual([]);
        expect(component.weaknessFeedbacks).toEqual([]);
        expect(component.tipsFeedbacks).toEqual([]);
    });

    it('does not apply a stale response from the previous game', async () => {
        component.games = await TestBed.inject(GameService).getAllGames();
        let resolveGameA!: (feedback: AnalysisFeedbackGroup) => void;
        let resolveGameB!: (feedback: AnalysisFeedbackGroup) => void;
        const gameAPromise = new Promise<AnalysisFeedbackGroup>((resolve) => {
            resolveGameA = resolve;
        });
        const gameBPromise = new Promise<AnalysisFeedbackGroup>((resolve) => {
            resolveGameB = resolve;
        });
        trainingService.getOverallFeedbacks.and.callFake((gameId) =>
            gameId === 'game-a' ? gameAPromise : gameBPromise,
        );

        component.selectedGame = 'Game A';
        const firstRequest = component.updateFeedbacks();
        component.selectedGame = 'Game B';
        const secondRequest = component.updateFeedbacks();

        resolveGameB({
            strengths: [{ message: 'current' } as never],
            weaknesses: [],
            tips: [],
        });
        await secondRequest;
        resolveGameA({
            strengths: [{ message: 'stale' } as never],
            weaknesses: [],
            tips: [],
        });
        await firstRequest;

        expect(component.strengthFeedbacks[0].message).toBe('current');
    });
});
