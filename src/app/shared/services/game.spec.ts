import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { Game } from './game';

describe('Game', () => {
    let service: Game;
    let calls: Array<{ command: string; payload?: Record<string, unknown> }>;

    beforeEach(() => {
        calls = [];
        mockIPC((command, payload) => {
            calls.push({
                command,
                payload: payload as Record<string, unknown> | undefined,
            });
            return command === 'select_game_folder' ? 'C:\\Games\\ACC' : [];
        });
        TestBed.configureTestingModule({});
        service = TestBed.inject(Game);
    });

    afterEach(() => clearMocks());

    it('forwards game tracking and lookup commands', async () => {
        await service.initializeGameTracking(true);

        expect(await service.getAllGames()).toEqual([]);
        expect(calls).toEqual([
            {
                command: 'initialize_game_tracking',
                payload: { autoDetectGames: true },
            },
            { command: 'get_all_games', payload: {} },
        ]);
    });

    it('forwards location updates and folder selection arguments', async () => {
        await service.updateGameLocation('acc', 'C:\\Games\\ACC');
        expect(await service.selectGameFolder('C:\\Games')).toBe(
            'C:\\Games\\ACC',
        );

        await service.selectGameFolder();
        expect(calls).toEqual([
            {
                command: 'update_game_location',
                payload: { gameId: 'acc', location: 'C:\\Games\\ACC' },
            },
            {
                command: 'select_game_folder',
                payload: { defaultPath: 'C:\\Games' },
            },
            {
                command: 'select_game_folder',
                payload: { defaultPath: undefined },
            },
        ]);
    });
});
