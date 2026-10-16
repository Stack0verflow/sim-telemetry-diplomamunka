import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import {
    Session as SessionInterface,
    SessionSyncMetadataUpdate,
} from '../../shared/interfaces/Session';
import { CleanedTelemetry } from '../interfaces/Telemetry';

@Injectable({
    providedIn: 'root',
})
export class Session {
    getAllSessions(): Promise<SessionInterface[]> {
        return invoke('get_all_sessions');
    }

    /**
     * Retrieves a session by its ID.
     *
     * @param sessionId The ID of the session to retrieve.
     * @returns A promise that resolves to the given session object.
     */
    getSessionById(sessionId: string): Promise<SessionInterface> {
        return invoke('get_session_by_id', { sessionId });
    }

    /**
     * Updates the synchronization metadata for a list of sessions.
     *
     * @param updates A list of session synchronization metadata updates to apply.
     * @returns A promise that resolves when the updates have been applied.
     */
    updateSyncMetadata(updates: SessionSyncMetadataUpdate[]): Promise<void> {
        return invoke('update_session_sync_metadata', { updates });
    }

    loadLapTelemetry(lapId: string): Promise<CleanedTelemetry[]> {
        return invoke('load_lap_telemetry', { lapId });
    }

    reanalyzeSession(sessionId: string): Promise<void> {
        return invoke('reanalyze_session', { sessionId });
    }
}
