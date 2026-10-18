import { signal, WritableSignal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import {
    DEFAULT_USER_SETTINGS,
    User as UserModel,
    UserSettings,
} from '../interfaces/User';
import { Auth } from './auth';
import { SessionSynchronization } from './session-synchronization';
import { SessionSynchronizationTriggers } from './session-synchronization-triggers';
import { User } from './user';

describe('SessionSynchronizationTriggers', () => {
    let service: SessionSynchronizationTriggers;
    let authService: jasmine.SpyObj<Auth>;
    let sessionSynchronization: jasmine.SpyObj<SessionSynchronization>;
    let userService: jasmine.SpyObj<User>;
    let currentUserState: WritableSignal<UserModel | null>;
    let settings: UserSettings;

    const authenticatedUser: UserModel = {
        id: 'user-a',
        username: 'Driver',
        email: 'driver@example.com',
        createdAt: '2026-10-01T10:00:00Z',
        updatedAt: '2026-10-01T10:00:00Z',
    };

    beforeEach(() => {
        mockIPC(() => undefined, { shouldMockEvents: true });

        currentUserState = signal<UserModel | null>(authenticatedUser);
        authService = jasmine.createSpyObj<Auth>('Auth', [], {
            currentUser: currentUserState.asReadonly(),
        });
        sessionSynchronization = jasmine.createSpyObj<SessionSynchronization>(
            'SessionSynchronization',
            ['synchronizeOneAutomatically'],
        );
        userService = jasmine.createSpyObj<User>('User', ['getSettings']);
        settings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_sessions: true,
            session_sync_mode: 'after_session',
            synced_session_visibility: 'private',
        };

        sessionSynchronization.synchronizeOneAutomatically.and.resolveTo();
        userService.getSettings.and.callFake(() => settings);

        TestBed.configureTestingModule({
            providers: [
                { provide: Auth, useValue: authService },
                {
                    provide: SessionSynchronization,
                    useValue: sessionSynchronization,
                },
                { provide: User, useValue: userService },
            ],
        });
        service = TestBed.inject(SessionSynchronizationTriggers);
    });

    afterEach(() => clearMocks());

    it('registers application listeners once and synchronizes finalized sessions', async () => {
        await service.initialize();
        await service.initialize();

        await emit('session_finalized', { session_id: 'session-a' });
        await Promise.resolve();

        expect(userService.getSettings).toHaveBeenCalledTimes(1);
        expect(
            sessionSynchronization.synchronizeOneAutomatically,
        ).toHaveBeenCalledOnceWith('session-a', 'private');
    });

    it('synchronizes completed and failed analysis updates but ignores transient statuses', async () => {
        await service.initialize();

        for (const status of ['not_started', 'queued', 'running'] as const) {
            await emit('analysis_status_changed', {
                session_id: `session-${status}`,
                status,
            });
        }
        await emit('analysis_status_changed', {
            session_id: 'session-completed',
            status: 'completed',
        });
        await emit('analysis_status_changed', {
            session_id: 'session-failed',
            status: 'failed',
        });
        await Promise.resolve();

        expect(userService.getSettings).toHaveBeenCalledTimes(5);
        expect(
            sessionSynchronization.synchronizeOneAutomatically.calls.allArgs(),
        ).toEqual([
            ['session-completed', 'private'],
            ['session-failed', 'private'],
        ]);
    });

    it('silently skips disabled, startup-only and unauthenticated events', async () => {
        await service.initialize();

        settings = { ...settings, auto_sync_sessions: false };
        await emit('session_finalized', { session_id: 'disabled' });

        settings = {
            ...settings,
            auto_sync_sessions: true,
            session_sync_mode: 'startup_only',
        };
        await emit('session_finalized', { session_id: 'startup-only' });

        settings = { ...settings, session_sync_mode: 'after_session' };
        currentUserState.set(null);
        await emit('session_finalized', { session_id: 'unauthenticated' });
        await Promise.resolve();

        expect(userService.getSettings).toHaveBeenCalledTimes(3);
        expect(
            sessionSynchronization.synchronizeOneAutomatically,
        ).not.toHaveBeenCalled();
    });

    it('reads current settings and visibility for every event', async () => {
        await service.initialize();

        await emit('session_finalized', { session_id: 'session-private' });
        settings = {
            ...settings,
            synced_session_visibility: 'public',
        };
        await emit('analysis_status_changed', {
            session_id: 'session-public',
            status: 'completed',
        });
        await Promise.resolve();

        expect(userService.getSettings).toHaveBeenCalledTimes(2);
        expect(
            sessionSynchronization.synchronizeOneAutomatically.calls.allArgs(),
        ).toEqual([
            ['session-private', 'private'],
            ['session-public', 'public'],
        ]);
    });

    it('contains and structurally logs background synchronization failures', async () => {
        const error = new Error('Server unavailable');
        sessionSynchronization.synchronizeOneAutomatically.and.rejectWith(
            error,
        );
        spyOn(console, 'error');
        await service.initialize();

        await emit('session_finalized', { session_id: 'session-a' });
        await new Promise((resolve) => setTimeout(resolve));

        expect(console.error).toHaveBeenCalledOnceWith(
            'Failed to synchronize a session automatically:',
            {
                event: 'session_synchronization_failed',
                trigger: 'session-finalized',
                kind: 'application',
                status: null,
                code: null,
                field: null,
                message: 'Server unavailable',
            },
        );
    });

    it('cleans up partial listener registration and permits retry', async () => {
        clearMocks();
        let listenCount = 0;
        let unlistenCount = 0;
        let failSecondListen = true;
        const error = new Error('Analysis listener unavailable');

        mockIPC((command) => {
            if (command === 'plugin:event|listen') {
                listenCount += 1;
                if (failSecondListen && listenCount === 2) {
                    return Promise.reject(error);
                }
                return listenCount;
            }

            if (command === 'plugin:event|unlisten') {
                unlistenCount += 1;
            }

            return undefined;
        });

        await expectAsync(service.initialize()).toBeRejectedWith(error);
        expect(unlistenCount).toBe(1);

        failSecondListen = false;
        await expectAsync(service.initialize()).toBeResolved();
        expect(listenCount).toBe(4);
    });
});
