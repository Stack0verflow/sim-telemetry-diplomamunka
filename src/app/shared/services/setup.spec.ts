import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { provideHttpClient } from '@angular/common/http';
import {
    HttpTestingController,
    provideHttpClientTesting,
} from '@angular/common/http/testing';

import { Setup } from './setup';
import { Setup as SetupInterface } from '../interfaces/Setup';
import { environment } from '../../../environments/environment';

describe('Setup', () => {
    let service: Setup;
    let httpTesting: HttpTestingController;
    let command: string;
    let payload: Record<string, unknown> | undefined;

    /**
     * Creates a `Setup` object.
     */
    function makeSetup(): SetupInterface {
        return {
            id: 'setup-a',
            name: 'Dry race',
            user_id: 'local-user',
            game_id: 'game-a',
            track_id: 'track-a',
            conditions: 'dry',
            created_at: '2026-10-01T10:00:00Z',
            last_updated_at: '2026-10-06T14:30:00Z',
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            source_path: 'C:\\setups\\dry.json',
            values_hash: 'hash-a',
            values: [
                {
                    category: 'tyres',
                    key: 'frontLeftPressure',
                    value: 26.5,
                },
                {
                    category: 'strategy',
                    key: 'fuel',
                    value: 50,
                    additional_value: '',
                    unit: '',
                },
            ],
        };
    }

    beforeEach(() => {
        mockIPC((invokedCommand, invokedPayload) => {
            command = invokedCommand;
            payload = invokedPayload as Record<string, unknown> | undefined;

            if (invokedCommand === 'update_setup_sync_metadata') {
                return ['session-a'];
            }

            return [{ id: 'setup-a' }];
        });
        TestBed.configureTestingModule({
            providers: [provideHttpClient(), provideHttpClientTesting()],
        });
        service = TestBed.inject(Setup);
        httpTesting = TestBed.inject(HttpTestingController);
    });

    afterEach(() => {
        httpTesting.verify();
        clearMocks();
    });

    it('loads all setups through the expected command', async () => {
        const setups = await service.getAllSetups();

        expect(command).toBe('get_all_setups');
        expect(setups).toEqual([{ id: 'setup-a' } as never]);
    });

    it('forwards setup metadata updates and returns affected sessions', async () => {
        const updates = [
            {
                id: 'setup-a',
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: 'user-a',
                server_is_public: false,
                refresh_dependent_session_links: true,
            },
        ];

        const affectedSessionIds = await service.updateSyncMetadata(updates);

        expect(command).toBe('update_setup_sync_metadata');
        expect(payload).toEqual({ updates });
        expect(affectedSessionIds).toEqual(['session-a']);
    });

    it('maps a local setup to the API upsert contract', () => {
        const request = service.setupToUpsertRequest(makeSetup(), true);

        expect(request).toEqual({
            id: 'setup-a',
            name: 'Dry race',
            gameId: 'game-a',
            trackId: 'track-a',
            carId: null,
            conditions: 'dry',
            valuesHash: 'hash-a',
            createdAt: '2026-10-01T10:00:00Z',
            lastUpdatedAt: '2026-10-06T14:30:00Z',
            isPublic: true,
            values: [
                {
                    category: 'tyres',
                    key: 'frontLeftPressure',
                    value: 26.5,
                    additionalValue: null,
                    unit: null,
                },
                {
                    category: 'strategy',
                    key: 'fuel',
                    value: 50,
                    additionalValue: '',
                    unit: '',
                },
            ],
        });
    });

    it('sends bulk and single upsert requests with credentials', () => {
        const upsertRequest = service.setupToUpsertRequest(makeSetup(), false);

        service.syncSetups([upsertRequest]).subscribe();
        const syncRequest = httpTesting.expectOne(
            `${environment.apiBaseUrl}/setups/sync`,
        );

        expect(syncRequest.request.method).toBe('POST');
        expect(syncRequest.request.body).toEqual([upsertRequest]);
        expect(syncRequest.request.withCredentials).toBeTrue();

        syncRequest.flush({ results: [] });

        service.upsertSetup(upsertRequest).subscribe();
        const singleRequest = httpTesting.expectOne(
            `${environment.apiBaseUrl}/setups/upsert`,
        );

        expect(singleRequest.request.method).toBe('POST');
        expect(singleRequest.request.body).toEqual(upsertRequest);
        expect(singleRequest.request.withCredentials).toBeTrue();

        singleRequest.flush({ results: [] });
    });

    it('deletes an encoded setup ID with credentials', () => {
        service.deleteRemoteSetup('setup/a').subscribe();

        const request = httpTesting.expectOne(
            `${environment.apiBaseUrl}/setups/setup%2Fa`,
        );
        expect(request.request.method).toBe('DELETE');
        expect(request.request.withCredentials).toBeTrue();
        request.flush({ results: [{ id: 'setup/a', status: 'deleted' }] });
    });
});
