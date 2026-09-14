import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks';

import { SystemTray } from './system-tray';
import { User } from './user';
import { DEFAULT_USER_SETTINGS } from '../interfaces/User';

describe('SystemTray', () => {
    let service: SystemTray;
    let userService: jasmine.SpyObj<User>;
    let ipcCommands: string[];
    let hideError: Error | undefined;

    beforeEach(() => {
        ipcCommands = [];
        hideError = undefined;
        mockWindows('main');
        mockIPC(
            (command) => {
                ipcCommands.push(command);
                if (command === 'plugin:window|hide' && hideError) {
                    return Promise.reject(hideError);
                }
                return undefined;
            },
            { shouldMockEvents: true },
        );

        userService = jasmine.createSpyObj<User>('User', ['getSettings']);
        userService.getSettings.and.returnValue(DEFAULT_USER_SETTINGS);
        TestBed.configureTestingModule({
            providers: [{ provide: User, useValue: userService }],
        });
        service = TestBed.inject(SystemTray);
    });

    afterEach(() => clearMocks());

    it('initializes the close handler only once', async () => {
        await service.initializeCloseHandler();
        await service.initializeCloseHandler();

        expect(service.initialized).toBeTrue();
    });

    it('prevents closing and hides the window when tray minimizing is enabled', async () => {
        await service.initializeCloseHandler();

        await emit('tauri://close-requested');
        await Promise.resolve();

        expect(userService.getSettings).toHaveBeenCalled();
        expect(ipcCommands).toContain('plugin:window|hide');
        expect(ipcCommands).not.toContain('plugin:window|destroy');
    });

    it('allows closing when tray minimizing is disabled', async () => {
        userService.getSettings.and.returnValue({
            ...DEFAULT_USER_SETTINGS,
            minimize_to_system_tray: false,
        });

        await service.initializeCloseHandler();
        await emit('tauri://close-requested');
        await Promise.resolve();

        expect(ipcCommands).not.toContain('plugin:window|hide');
        expect(ipcCommands).toContain('plugin:window|destroy');
    });

    it('logs failures to hide the window', async () => {
        hideError = new Error('Hide failed');
        spyOn(console, 'error');

        await service.initializeCloseHandler();
        await emit('tauri://close-requested');
        await new Promise((resolve) => setTimeout(resolve));

        expect(console.error).toHaveBeenCalledWith(
            'Failed to hide the app in the system tray:',
            hideError,
        );
    });
});
