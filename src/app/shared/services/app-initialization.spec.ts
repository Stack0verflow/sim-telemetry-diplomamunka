import { HttpErrorResponse } from '@angular/common/http';
import { signal, WritableSignal } from '@angular/core';
import { fakeAsync, flushMicrotasks, TestBed } from '@angular/core/testing';
import { of, throwError } from 'rxjs';
import { DEFAULT_USER_SETTINGS, User as UserModel } from '../interfaces/User';
import { AppInitialization } from './app-initialization';
import { Auth } from './auth';
import { Common } from './common';
import { Game } from './game';
import { SetupSynchronization } from './setup-synchronization';
import { Startup } from './startup';
import { SystemTray } from './system-tray';

describe('AppInitialization', () => {
    let service: AppInitialization;
    let authService: jasmine.SpyObj<Auth>;
    let commonService: jasmine.SpyObj<Common>;
    let gameService: jasmine.SpyObj<Game>;
    let setupSynchronization: jasmine.SpyObj<SetupSynchronization>;
    let startupService: jasmine.SpyObj<Startup>;
    let systemTrayService: jasmine.SpyObj<SystemTray>;
    let currentUserState: WritableSignal<UserModel | null>;

    const authenticatedUser: UserModel = {
        id: 'user-1',
        username: 'Driver',
        email: 'driver@example.com',
        createdAt: '2026-01-01T00:00:00.000Z',
        updatedAt: '2026-01-01T00:00:00.000Z',
    };

    beforeEach(() => {
        currentUserState = signal<UserModel | null>(null);
        authService = jasmine.createSpyObj<Auth>('Auth', ['me'], {
            currentUser: currentUserState.asReadonly(),
        });
        commonService = jasmine.createSpyObj<Common>('Common', [
            'openSnackBar',
        ]);
        gameService = jasmine.createSpyObj<Game>('Game', [
            'initializeGameTracking',
        ]);
        setupSynchronization = jasmine.createSpyObj<SetupSynchronization>(
            'SetupSynchronization',
            ['synchronizeAll'],
        );
        startupService = jasmine.createSpyObj<Startup>('Startup', [
            'initializeWindow',
            'setLaunchOnSystemStartup',
        ]);
        systemTrayService = jasmine.createSpyObj<SystemTray>('SystemTray', [
            'initializeCloseHandler',
        ]);

        authService.me.and.returnValue(of(null));
        gameService.initializeGameTracking.and.resolveTo();
        setupSynchronization.synchronizeAll.and.resolveTo();
        startupService.initializeWindow.and.resolveTo();
        startupService.setLaunchOnSystemStartup.and.resolveTo();
        systemTrayService.initializeCloseHandler.and.resolveTo();

        TestBed.configureTestingModule({
            providers: [
                { provide: Auth, useValue: authService },
                { provide: Common, useValue: commonService },
                { provide: Game, useValue: gameService },
                {
                    provide: SetupSynchronization,
                    useValue: setupSynchronization,
                },
                { provide: Startup, useValue: startupService },
                { provide: SystemTray, useValue: systemTrayService },
            ],
        });
        service = TestBed.inject(AppInitialization);
    });

    it('waits for discovery and synchronization before releasing the startup barrier', fakeAsync(() => {
        let completeTracking!: () => void;
        let completeSynchronization!: () => void;
        const trackingComplete = new Promise<void>((resolve) => {
            completeTracking = resolve;
        });
        const synchronizationComplete = new Promise<void>((resolve) => {
            completeSynchronization = resolve;
        });
        const settings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_setups: true,
            synced_setup_visibility: 'public' as const,
        };

        currentUserState.set(authenticatedUser);
        gameService.initializeGameTracking.and.returnValue(trackingComplete);
        setupSynchronization.synchronizeAll.and.returnValue(
            synchronizationComplete,
        );

        let startupCompleted = false;
        void service.waitForStartup().then(() => (startupCompleted = true));
        void service.initialize(settings);

        flushMicrotasks();

        expect(service.status()).toBe('Detecting games and setups…');
        expect(setupSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(startupCompleted).toBeFalse();

        completeTracking();
        flushMicrotasks();

        expect(service.status()).toBe('Synchronizing setups…');
        expect(setupSynchronization.synchronizeAll).toHaveBeenCalledOnceWith(
            'public',
        );
        expect(startupCompleted).toBeFalse();

        completeSynchronization();
        flushMicrotasks();

        expect(systemTrayService.initializeCloseHandler).toHaveBeenCalled();
        expect(authService.me).toHaveBeenCalled();
        expect(startupService.initializeWindow).toHaveBeenCalledWith(false);
        expect(startupService.setLaunchOnSystemStartup).toHaveBeenCalledWith(
            false,
        );
        expect(gameService.initializeGameTracking).toHaveBeenCalledWith(true);
        expect(startupCompleted).toBeTrue();
    }));

    it('skips synchronization when unauthenticated', async () => {
        expect(authService.currentUser()).toBeNull();

        await service.initialize({
            ...DEFAULT_USER_SETTINGS,
            auto_sync_setups: true,
        });

        expect(setupSynchronization.synchronizeAll).not.toHaveBeenCalled();
    });

    it('continues startup and releases the barrier after a task fails', async () => {
        const error = new Error('Autostart unavailable');
        startupService.setLaunchOnSystemStartup.and.rejectWith(error);
        spyOn(console, 'error');

        await service.initialize(DEFAULT_USER_SETTINGS);
        await service.waitForStartup();

        expect(console.error).toHaveBeenCalledWith(
            'Failed to synchronize launch on system startup:',
            error,
        );
        expect(gameService.initializeGameTracking).toHaveBeenCalled();
    });

    it('continues startup when restoring the authenticated user fails', async () => {
        const error = new Error('Authentication unavailable');
        authService.me.and.returnValue(throwError(() => error));
        spyOn(console, 'error');

        await service.initialize(DEFAULT_USER_SETTINGS);
        await service.waitForStartup();

        expect(console.error).toHaveBeenCalledWith(
            'Failed to restore authenticated user:',
            error,
        );
        expect(systemTrayService.initializeCloseHandler).toHaveBeenCalled();
        expect(gameService.initializeGameTracking).toHaveBeenCalled();
        expect(commonService.openSnackBar).not.toHaveBeenCalled();
    });

    it('reports connection-refused authentication restoration as offline mode', async () => {
        const error = new HttpErrorResponse({
            status: 0,
            statusText: 'Unknown Error',
            error: new ProgressEvent('error'),
        });
        authService.me.and.returnValue(throwError(() => error));
        spyOn(console, 'error');

        await service.initialize(DEFAULT_USER_SETTINGS);
        await service.waitForStartup();

        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Unable to connect to the server. Continuing in offline mode.',
            'info',
            'Close',
            5000,
        );
        expect(setupSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(service.startupCompleted).toBeTrue();
    });

    it('preserves hidden autostart launches and completes after tracking fails', async () => {
        const error = new Error('Tracking unavailable');
        const settings = {
            ...DEFAULT_USER_SETTINGS,
            launch_in_background_on_system_startup: true,
            auto_sync_setups: true,
        };

        currentUserState.set(authenticatedUser);
        gameService.initializeGameTracking.and.rejectWith(error);
        spyOn(console, 'error');

        await service.initialize(settings);
        await service.waitForStartup();

        expect(startupService.initializeWindow).toHaveBeenCalledWith(true);
        expect(console.error).toHaveBeenCalledWith(
            'Failed to initialize game tracking:',
            error,
        );
        expect(setupSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(service.startupCompleted).toBeTrue();
    });

    it('skips synchronization when the user has disabled it', async () => {
        currentUserState.set(authenticatedUser);

        await service.initialize(DEFAULT_USER_SETTINGS);

        expect(setupSynchronization.synchronizeAll).not.toHaveBeenCalled();
    });

    it('logs synchronization failures and still completes startup', async () => {
        const error = new HttpErrorResponse({
            status: 403,
            error: {
                error: {
                    code: 'ORIGIN_NOT_ALLOWED',
                    message: 'Origin not allowed',
                },
            },
        });
        const settings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_setups: true,
        };

        currentUserState.set(authenticatedUser);
        setupSynchronization.synchronizeAll.and.rejectWith(error);
        spyOn(console, 'error');

        await service.initialize(settings);

        expect(console.error).toHaveBeenCalledWith(
            'Failed to synchronize setups during startup:',
            {
                event: 'setup_synchronization_failed',
                trigger: 'startup',
                kind: 'server_configuration',
                status: 403,
                code: 'ORIGIN_NOT_ALLOWED',
                field: null,
                message: 'Origin not allowed',
            },
        );
        expect(service.startupCompleted).toBeTrue();
    });

    it('keeps the loading screen visible until loading is finished', () => {
        expect(service.isLoading()).toBeTrue();
        expect(service.status()).toBe('Starting application…');

        service.setStatus('Loading Dashboard…');
        service.finishLoading();

        expect(service.status()).toBe('Loading Dashboard…');
        expect(service.isLoading()).toBeTrue();

        service.completeStartup();

        expect(service.isLoading()).toBeFalse();
    });

    it('keeps the loading screen visible until the initial page finishes', () => {
        service.completeStartup();

        expect(service.isLoading()).toBeTrue();

        service.finishLoading();

        expect(service.isLoading()).toBeFalse();
    });

    it('does not repeat startup or completion work', async () => {
        await service.initialize(DEFAULT_USER_SETTINGS);
        await service.initialize(DEFAULT_USER_SETTINGS);
        service.completeStartup();

        expect(systemTrayService.initializeCloseHandler).toHaveBeenCalledTimes(
            1,
        );
        expect(authService.me).toHaveBeenCalledTimes(1);
        expect(startupService.initializeWindow).toHaveBeenCalledTimes(1);
        expect(startupService.setLaunchOnSystemStartup).toHaveBeenCalledTimes(
            1,
        );
        expect(gameService.initializeGameTracking).toHaveBeenCalledTimes(1);
        expect(service.startupCompleted).toBeTrue();
    });
});
