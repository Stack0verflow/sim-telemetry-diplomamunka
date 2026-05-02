import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Game as GameInterface } from '../../shared/interfaces/Game';

@Injectable({
    providedIn: 'root',
})
export class Game {
    getAllGames(): Promise<GameInterface[]> {
        return invoke('get_all_games');
    }
}
