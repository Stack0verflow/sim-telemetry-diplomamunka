import { fakeAsync, flushMicrotasks, TestBed } from '@angular/core/testing';
import { of, throwError } from 'rxjs';
import { DEFAULT_USER_SETTINGS } from '../interfaces/User';
import { AppInitialization } from './app-initialization';
import { Auth } from './auth';
import { Game } from './game';
import { Startup } from './startup';
import { SystemTray } from './system-tray';

describe('AppInitialization', () => {
    let service: AppInitialization;
    let authService: jasmine.SpyObj<Auth>;
    let gameService: jasmine.SpyObj<Game>;
    let startupService: jasmine.SpyObj<Startup>;
    let systemTrayService: jasmine.SpyObj<SystemTray>;

    beforeEach(() => {
        authService = jasmine.createSpyObj<Auth>('Auth', ['me']);
        gameService = jasmine.createSpyObj<Game>('Game', [
            'initializeGameTracking',
        ]);
        startupService = jasmine.createSpyObj<Startup>('Startup', [
            'initializeWindow',
            'setLaunchOnSystemStartup',
        ]);
        systemTrayService = jasmine.createSpyObj<SystemTray>('SystemTray', [
            'initializeCloseHandler',
        ]);

        authService.me.and.returnValue(of(null));
        gameService.initializeGameTracking.and.resolveTo();
        startupService.initializeWindow.and.resolveTo();
        startupService.setLaunchOnSystemStartup.and.resolveTo();
        systemTrayService.initializeCloseHandler.and.resolveTo();

        TestBed.configureTestingModule({
            providers: [
                { provide: Auth, useValue: authService },
                { provide: Game, useValue: gameService },
                { provide: Startup, useValue: startupService },
                { provide: SystemTray, useValue: systemTrayService },
            ],
        });
        service = TestBed.inject(AppInitialization);
    });

    it('runs startup work before releasing the startup barrier', fakeAsync(() => {
        let completeTracking!: () => void;
        const trackingComplete = new Promise<void>((resolve) => {
            completeTracking = resolve;
        });

        gameService.initializeGameTracking.and.returnValue(trackingComplete);
        let startupCompleted = false;
        void service.waitForStartup().then(() => (startupCompleted = true));

        void service.initialize(DEFAULT_USER_SETTINGS);
        flushMicrotasks();

        expect(service.status()).toBe('Detecting games and setups…');
        expect(startupCompleted).toBeFalse();

        completeTracking();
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
    });

    it('preserves hidden autostart launches and completes after tracking fails', async () => {
        const error = new Error('Tracking unavailable');
        const settings = {
            ...DEFAULT_USER_SETTINGS,
            launch_in_background_on_system_startup: true,
        };

        gameService.initializeGameTracking.and.rejectWith(error);
        spyOn(console, 'error');

        await service.initialize(settings);
        await service.waitForStartup();

        expect(startupService.initializeWindow).toHaveBeenCalledWith(true);
        expect(console.error).toHaveBeenCalledWith(
            'Failed to initialize game tracking:',
            error,
        );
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
