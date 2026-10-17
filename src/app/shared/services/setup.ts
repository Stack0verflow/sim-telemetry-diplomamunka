import { HttpClient } from '@angular/common/http';
import { inject, Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Observable } from 'rxjs';
import { environment } from '../../../environments/environment';
import {
    Setup as SetupInterface,
    SetupSyncMetadataUpdate,
} from '../../shared/interfaces/Setup';
import {
    SetupDeleteResponse,
    SetupManifest,
    SetupSyncResponse,
    SetupUpsertRequest,
} from '../interfaces/SetupApi';

@Injectable({
    providedIn: 'root',
})
export class Setup {
    private readonly http = inject(HttpClient);
    private readonly apiUrl = `${environment.apiBaseUrl}/setups`;
    private readonly credentials = { withCredentials: true } as const;

    getAllSetups(): Promise<SetupInterface[]> {
        return invoke('get_all_setups');
    }

    /**
     * Updates the synchronization metadata for a list of setups.
     *
     * @param updates A list of setup synchronization metadata updates to apply.
     * @returns A promise that resolves to the IDs of sessions marked for setup-link refresh.
     */
    updateSyncMetadata(updates: SetupSyncMetadataUpdate[]): Promise<string[]> {
        return invoke('update_setup_sync_metadata', { updates });
    }

    /**
     * Gets the manifests for the authenticated user's setups.
     *
     * @returns An observable that emits an array of setup manifests.
     */
    getManifests(): Observable<SetupManifest[]> {
        return this.http.get<SetupManifest[]>(
            `${this.apiUrl}/me/manifest`,
            this.credentials,
        );
    }

    /**
     * Synchronizes a list of setups with the server.
     *
     * @param requests A list of setup upsert requests to synchronize.
     * @returns An observable that emits the synchronization response.
     */
    syncSetups(requests: SetupUpsertRequest[]): Observable<SetupSyncResponse> {
        return this.http.post<SetupSyncResponse>(
            `${this.apiUrl}/sync`,
            requests,
            this.credentials,
        );
    }

    /**
     * Sends a single setup upsert request to the server.
     *
     * @param request The setup upsert request to send.
     * @returns An observable that emits the synchronization response.
     */
    upsertSetup(request: SetupUpsertRequest): Observable<SetupSyncResponse> {
        return this.http.post<SetupSyncResponse>(
            `${this.apiUrl}/upsert`,
            request,
            this.credentials,
        );
    }

    /**
     * Deletes a remote setup by its ID.
     *
     * @param setupId The ID of the setup to delete.
     * @returns An observable that emits the deletion response.
     */
    deleteRemoteSetup(setupId: string): Observable<SetupDeleteResponse> {
        return this.http.delete<SetupDeleteResponse>(
            `${this.apiUrl}/${encodeURIComponent(setupId)}`,
            this.credentials,
        );
    }

    /**
     * Converts a local setup to the API upsert request format.
     *
     * @param setup The setup to convert.
     * @param isPublic A boolean indicating whether the setup should be public or not.
     * @returns The API upsert request corresponding to the local setup.
     */
    setupToUpsertRequest(
        setup: SetupInterface,
        isPublic: boolean,
    ): SetupUpsertRequest {
        return {
            id: setup.id,
            name: setup.name,
            gameId: setup.game_id,
            trackId: setup.track_id,
            carId: setup.car_id ?? null,
            conditions: setup.conditions,
            valuesHash: setup.values_hash,
            createdAt: setup.created_at,
            lastUpdatedAt: setup.last_updated_at,
            isPublic,
            values: setup.values.map((value) => ({
                category: value.category,
                key: value.key,
                value: value.value,
                additionalValue: value.additional_value ?? null,
                unit: value.unit ?? null,
            })),
        };
    }
}
