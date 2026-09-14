import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { Startup } from './startup';

describe('Startup', () => {
    let service: Startup;
    let calls: Array<{ command: string; payload?: Record<string, unknown> }>;

    beforeEach(() => {
        calls = [];
        mockIPC((command, payload) => {
            calls.push({
                command,
                payload: payload as Record<string, unknown> | undefined,
            });
        });
        TestBed.configureTestingModule({});
        service = TestBed.inject(Startup);
    });

    afterEach(() => clearMocks());

    it('forwards startup window and autostart preferences', async () => {
        await service.initializeWindow(true);
        await service.setLaunchOnSystemStartup(false);

        expect(calls).toEqual([
            {
                command: 'initialize_startup_window',
                payload: { launchInBackground: true },
            },
            {
                command: 'set_launch_on_system_startup',
                payload: { enabled: false },
            },
        ]);
    });
});
