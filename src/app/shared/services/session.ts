import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Session as SessionInterface } from '../../shared/interfaces/Session';

@Injectable({
    providedIn: 'root',
})
export class Session {
    getAllSessions(): Promise<SessionInterface[]> {
        return invoke('get_all_sessions');
    }
}
