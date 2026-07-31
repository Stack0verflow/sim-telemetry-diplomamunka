import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Game as GameInterface } from '../../shared/interfaces/Game';

@Injectable({
    providedIn: 'root',
})
export class Game {
    initializeGameTracking(autoDetectGames: boolean): Promise<void> {
        return invoke('initialize_game_tracking', { autoDetectGames });
    }

    getAllGames(): Promise<GameInterface[]> {
        return invoke('get_all_games');
    }

    updateGameLocation(
        gameId: string,
        location: string,
    ): Promise<GameInterface> {
        return invoke('update_game_location', { gameId, location });
    }

    selectGameFolder(defaultPath?: string): Promise<string | null> {
        return invoke('select_game_folder', { defaultPath });
    }
}
