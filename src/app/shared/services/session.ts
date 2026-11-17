import { HttpClient } from '@angular/common/http';
import { inject, Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { Observable } from 'rxjs';
import { environment } from '../../../environments/environment';
import {
    Session as SessionInterface,
    SessionSyncMetadataUpdate,
} from '../../shared/interfaces/Session';
import {
    SessionDeleteResponse,
    SessionManifest,
    SessionSyncResponse,
    SessionUpsertRequest,
    SessionVisibilityRequest,
    SessionVisibilityResponse,
} from '../interfaces/SessionApi';
import { CleanedTelemetry } from '../interfaces/Telemetry';
import { buildSessionUpsertRequest } from '../utilities/session-canonicalization';
import {
    SessionAiAnalysis,
    SessionAiAnalysisStatusEvent,
} from '../interfaces/SessionAiAnalysis';

@Injectable({
    providedIn: 'root',
})
export class Session {
    private readonly http = inject(HttpClient);
    private readonly apiUrl = `${environment.apiBaseUrl}/sessions`;
    private readonly credentials = { withCredentials: true } as const;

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

    /**
     * Converts a local session object to a validated `SessionUpsertRequest`.
     *
     * @param session The local session to convert.
     * @param isPublic Whether the synchronized session should be public or not.
     * @returns A promise that resolves to the normalized request and metadata hash.
     */
    sessionToUpsertRequest(
        session: SessionInterface,
        isPublic: boolean,
    ): Promise<SessionUpsertRequest> {
        return buildSessionUpsertRequest(session, isPublic);
    }

    /**
     * Gets the manifests for the authenticated user's sessions.
     *
     * @returns An observable that emits an array of session manifests.
     */
    getManifests(): Observable<SessionManifest[]> {
        return this.http.get<SessionManifest[]>(
            `${this.apiUrl}/me/manifest`,
            this.credentials,
        );
    }

    /**
     * Synchronizes a list of sessions with the server.
     *
     * @param requests A list of session upsert requests to synchronize.
     * @returns An observable that emits the synchronization response.
     */
    syncSessions(
        requests: SessionUpsertRequest[],
    ): Observable<SessionSyncResponse> {
        return this.http.post<SessionSyncResponse>(
            `${this.apiUrl}/sync`,
            requests,
            this.credentials,
        );
    }

    /**
     * Sends a single session upsert request to the server.
     *
     * @param request The session upsert request to send.
     * @returns An observable that emits the synchronization response.
     */
    upsertSession(
        request: SessionUpsertRequest,
    ): Observable<SessionSyncResponse> {
        return this.http.post<SessionSyncResponse>(
            `${this.apiUrl}/upsert`,
            request,
            this.credentials,
        );
    }

    /**
     * Updates the visibility of a remote session.
     *
     * @param sessionId The ID of the session to update the visibility for.
     * @param isPublic Whether the session should be public or not.
     * @returns An observable that emits the session visibility response.
     */
    updateRemoteVisibility(
        sessionId: string,
        isPublic: boolean,
    ): Observable<SessionVisibilityResponse> {
        const request: SessionVisibilityRequest = { isPublic };

        return this.http.patch<SessionVisibilityResponse>(
            `${this.apiUrl}/${encodeURIComponent(sessionId)}/visibility`,
            request,
            this.credentials,
        );
    }

    /**
     * Deletes a remote session by its ID.
     *
     * @param sessionId The ID of the session to delete.
     * @returns An observable that emits the deletion response.
     */
    deleteRemoteSession(sessionId: string): Observable<SessionDeleteResponse> {
        return this.http.delete<SessionDeleteResponse>(
            `${this.apiUrl}/${encodeURIComponent(sessionId)}`,
            this.credentials,
        );
    }

    loadLapTelemetry(lapId: string): Promise<CleanedTelemetry[]> {
        return invoke('load_lap_telemetry', { lapId });
    }

    reanalyzeSession(sessionId: string): Promise<void> {
        return invoke('reanalyze_session', { sessionId });
    }

    getSessionAiAnalysis(sessionId: string): Promise<SessionAiAnalysis | null> {
        return invoke('get_session_ai_analysis', { sessionId });
    }

    retrySessionAiAnalysis(sessionId: string): Promise<void> {
        return invoke('retry_session_ai_analysis', { sessionId });
    }

    listenToSessionAiAnalysisStatusChanges(
        handler: (event: SessionAiAnalysisStatusEvent) => void,
    ): Promise<UnlistenFn> {
        return listen<SessionAiAnalysisStatusEvent>(
            'session_ai_analysis_status_changed',
            (event) => handler(event.payload),
        );
    }
}
