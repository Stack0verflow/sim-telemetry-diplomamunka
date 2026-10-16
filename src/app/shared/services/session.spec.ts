import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { Session } from './session';

describe('Session', () => {
    let service: Session;
    let calls: Array<{ command: string; payload?: Record<string, unknown> }>;

    beforeEach(() => {
        calls = [];
        mockIPC((command, payload) => {
            calls.push({
                command,
                payload: payload as Record<string, unknown> | undefined,
            });
            return [];
        });
        TestBed.configureTestingModule({});
        service = TestBed.inject(Session);
    });

    afterEach(() => clearMocks());

    it('forwards every session command and identifier', async () => {
        expect(await service.getAllSessions()).toEqual([]);
        await service.getSessionById('session-a');
        expect(await service.loadLapTelemetry('lap-a')).toEqual([]);

        await service.updateSyncMetadata([
            {
                id: 'session-a',
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: 'user-a',
                server_is_public: false,
                last_synced_metadata_hash: 'hash-a',
                needs_setup_link_refresh: false,
            },
        ]);

        await service.reanalyzeSession('session-a');

        expect(calls).toEqual([
            { command: 'get_all_sessions', payload: {} },
            {
                command: 'get_session_by_id',
                payload: { sessionId: 'session-a' },
            },
            { command: 'load_lap_telemetry', payload: { lapId: 'lap-a' } },
            {
                command: 'update_session_sync_metadata',
                payload: {
                    updates: [
                        {
                            id: 'session-a',
                            is_synced: true,
                            sync_excluded: false,
                            sync_owner_id: 'user-a',
                            server_is_public: false,
                            last_synced_metadata_hash: 'hash-a',
                            needs_setup_link_refresh: false,
                        },
                    ],
                },
            },
            {
                command: 'reanalyze_session',
                payload: { sessionId: 'session-a' },
            },
        ]);
    });
});
