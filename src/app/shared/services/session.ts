import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Session as SessionInterface } from '../../shared/interfaces/Session';
import { CleanedTelemetry } from '../interfaces/Telemetry';

@Injectable({
    providedIn: 'root',
})
export class Session {
    getAllSessions(): Promise<SessionInterface[]> {
        return invoke('get_all_sessions');
    }

    loadLapTelemetry(lapId: string): Promise<CleanedTelemetry[]> {
        return invoke('load_lap_telemetry', { lapId });
    }

    reanalyzeSession(sessionId: string): Promise<void> {
        return invoke('reanalyze_session', { sessionId });
    }
}
