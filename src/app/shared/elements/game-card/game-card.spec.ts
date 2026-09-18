import { Router } from '@angular/router';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { GameCard } from './game-card';
import { Game } from '../../interfaces/Game';
import { Session } from '../../interfaces/Session';
import { Common } from '../../services/common';
import { Session as SessionService } from '../../services/session';

describe('GameCard', () => {
    let commonService: jasmine.SpyObj<Common>;
    let sessionService: jasmine.SpyObj<SessionService>;
    let router: jasmine.SpyObj<Router>;
    let startError: unknown;

    const game: Game = {
        id: 'game-a',
        name: 'Game A',
        abbreviation: 'GA',
        is_auto_detected: false,
    };

    /**
     * Creates a new `Session` object with the specified parameters.
     * @param id The ID of the session.
     * @param gameId The ID of the game associated with the session.
     * @param endedAt The end date of the session.
     * @returns A new `Session` object.
     */
    function makeSession(id: string, gameId: string, endedAt: string): Session {
        return {
            id,
            game_id: gameId,
            ended_at: endedAt,
        } as Session;
    }

    /**
     * Creates a new `GameCard` component instance.
     * @returns A new `GameCard` component instance.
     */
    function createComponent(): GameCard {
        const component = new GameCard(commonService, sessionService, router);
        component.game = game;

        return component;
    }

    beforeEach(() => {
        startError = undefined;
        mockIPC((command) => {
            if (command === 'start_game' && startError !== undefined) {
                throw startError;
            }
            return undefined;
        });

        commonService = jasmine.createSpyObj<Common>('Common', [
            'openSnackBar',
        ]);
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
        ]);
        router = jasmine.createSpyObj<Router>('Router', ['navigate']);

        sessionService.getAllSessions.and.resolveTo([]);
        router.navigate.and.resolveTo(true);
    });

    afterEach(() => clearMocks());

    it('starts loading and stores sessions', async () => {
        const component = createComponent();
        const sessions = [makeSession('one', game.id, '2026-09-01')];

        sessionService.getAllSessions.and.resolveTo(sessions);
        const load = spyOn(component, 'loadInitialData').and.resolveTo();

        component.ngOnInit();
        expect(load).toHaveBeenCalled();

        load.and.callThrough();
        await component.loadInitialData();

        expect(component.sessions).toBe(sessions);
    });

    it('finds the latest game session and counts matching sessions', () => {
        const component = createComponent();
        component.sessions = [
            makeSession('old', game.id, '2026-09-01'),
            makeSession('other', 'game-b', '2026-09-10'),
            makeSession('new', game.id, '2026-09-03'),
        ];

        expect(component.getLastPlayedDate()).toBe('2026-09-03');
        expect(component.getSessionNumber()).toBe(2);
    });

    it('starts the game and navigates to an automatically started session', async () => {
        const component = createComponent();

        await component.startGame();

        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Starting game...',
            'info',
        );
        expect(router.navigate).toHaveBeenCalledWith(['/live-session'], {
            info: { autoStartSession: true },
        });
    });

    it('reports string, Error and unknown start failures', async () => {
        const component = createComponent();

        startError = 'Executable missing';
        await component.startGame();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Executable missing',
            'error',
        );

        startError = new Error('Launch failed');
        await component.startGame();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Launch failed',
            'error',
        );

        startError = { reason: 'unknown' };
        await component.startGame();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Failed to start game',
            'error',
        );
        expect(router.navigate).not.toHaveBeenCalled();
    });
});
