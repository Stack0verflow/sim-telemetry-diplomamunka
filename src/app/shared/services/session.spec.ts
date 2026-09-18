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
        expect(await service.loadLapTelemetry('lap-a')).toEqual([]);

        await service.reanalyzeSession('session-a');

        expect(calls).toEqual([
            { command: 'get_all_sessions', payload: {} },
            { command: 'load_lap_telemetry', payload: { lapId: 'lap-a' } },
            {
                command: 'reanalyze_session',
                payload: { sessionId: 'session-a' },
            },
        ]);
    });
});
