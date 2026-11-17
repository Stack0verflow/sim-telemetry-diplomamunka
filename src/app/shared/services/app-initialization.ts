import { Injectable, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { UserSettings } from '../interfaces/User';
import { Auth } from './auth';
import { Common } from './common';
import { Game } from './game';
import { SessionSynchronization } from './session-synchronization';
import { SessionSynchronizationTriggers } from './session-synchronization-triggers';
import { SetupSynchronization } from './setup-synchronization';
import { Startup } from './startup';
import { SystemTray } from './system-tray';
import { LocalModel } from './local-model';
import { createApiFailureLog, normalizeApiError } from '../utilities/api-error';

@Injectable({
    providedIn: 'root',
})
export class AppInitialization {
    readonly loadingSignal = signal(true);
    readonly statusSignal = signal('Starting application…');
    readonly startupCompletePromise: Promise<void>;
    resolveStartup!: () => void;
    startupStarted = false;
    startupCompleted = false;
    initialPageCompleted = false;

    readonly isLoading = this.loadingSignal.asReadonly();
    readonly status = this.statusSignal.asReadonly();

    constructor(
        private authService: Auth,
        private commonService: Common,
        private gameService: Game,
        private localModelService: LocalModel,
        private sessionSynchronization: SessionSynchronization,
        private sessionSynchronizationTriggers: SessionSynchronizationTriggers,
        private setupSynchronization: SetupSynchronization,
        private startupService: Startup,
        private systemTrayService: SystemTray,
    ) {
        // initialize the startup complete promise to be resolved when startup is complete
        this.startupCompletePromise = new Promise<void>((resolve) => {
            this.resolveStartup = resolve;
        });
    }

    /**
     * Initializes the application with the given user settings.
     * @param settings The user settings to use for initialization.
     * @returns A promise that resolves when the initialization process is complete.
     */
    async initialize(settings: UserSettings): Promise<void> {
        if (this.startupStarted) {
            return this.waitForStartup();
        }

        this.startupStarted = true;
        this.setStatus('Preparing system...');

        // start the initialization process for system integration tasks
        try {
            await this.runStartupTask(
                () =>
                    this.localModelService
                        .configureRuntime(settings.enable_hardware_acceleration)
                        .then(() => undefined),
                'Failed to configure local AI hardware acceleration:',
            );
            await this.runStartupTask(
                () => this.restoreAuthentication(),
                'Failed to restore authenticated user:',
            );
            await this.runStartupTask(
                () => this.sessionSynchronizationTriggers.initialize(),
                'Failed to initialize automatic session synchronization:',
            );
            await this.runStartupTask(
                () => this.systemTrayService.initializeCloseHandler(),
                'Failed to initialize system tray close handling:',
            );
            await this.runStartupTask(
                () =>
                    this.startupService.initializeWindow(
                        settings.launch_in_background_on_system_startup,
                    ),
                'Failed to initialize startup window visibility:',
            );
            await this.runStartupTask(
                () =>
                    this.startupService.setLaunchOnSystemStartup(
                        settings.launch_on_system_startup,
                    ),
                'Failed to synchronize launch on system startup:',
            );

            this.setStatus('Detecting games and setups…');
            const discoverySucceeded = await this.runStartupTask(
                () =>
                    this.gameService.initializeGameTracking(
                        settings.auto_detect_games,
                    ),
                'Failed to initialize game tracking:',
            );

            // only attempt to synchronize setups if:
            // 1. game discovery succeeded
            // 2. auto-sync is enabled
            // 3. the user is authenticated
            if (
                discoverySucceeded &&
                settings.auto_sync_setups &&
                this.authService.currentUser()
            ) {
                this.setStatus('Synchronizing setups…');
                await this.runStartupTask(
                    () =>
                        this.setupSynchronization.synchronizeAll(
                            settings.synced_setup_visibility,
                        ),
                    'Failed to synchronize setups during startup:',
                    (error) =>
                        createApiFailureLog(
                            'setup_synchronization_failed',
                            'startup',
                            normalizeApiError(
                                error,
                                'Setup synchronization failed',
                            ),
                        ),
                );
            }

            // session synchronization is independent of setup synchronization:
            // if setup synchronization fails for a non-authentication reason,
            // unknown setup IDs are accepted by the session API and will be
            // repaired after a later setup synchronization
            if (settings.auto_sync_sessions && this.authService.currentUser()) {
                this.setStatus('Synchronizing sessions…');
                await this.runStartupTask(
                    () =>
                        this.sessionSynchronization.synchronizeAll(
                            settings.synced_session_visibility,
                        ),
                    'Failed to synchronize sessions during startup:',
                    (error) =>
                        createApiFailureLog(
                            'session_synchronization_failed',
                            'startup',
                            normalizeApiError(
                                error,
                                'Session synchronization failed',
                            ),
                        ),
                );
            }
        } finally {
            this.completeStartup();
        }
    }

    /**
     * Restores the authenticated user, falling back to guest mode when the
     * authentication server cannot be reached.
     *
     * @returns A promise that resolves when the authentication process is complete.
     * @throws An error if the process fails for any reasons other than network connectivity.
     */
    private async restoreAuthentication(): Promise<void> {
        try {
            await firstValueFrom(this.authService.me());
        } catch (error) {
            const failure = normalizeApiError(
                error,
                'Failed to restore authenticated user',
            );

            // if there's a network error, that means the server cannot be reached
            if (failure.kind === 'network') {
                this.commonService.openSnackBar(
                    'Unable to connect to the server. Continuing in offline mode.',
                    'info',
                    'Close',
                    5000,
                );
            }

            throw error;
        }
    }

    /**
     * Waits for the startup process to complete.
     * @returns A promise that resolves when the startup process is complete.
     */
    waitForStartup(): Promise<void> {
        return this.startupCompletePromise;
    }

    /**
     * Sets the current status of the startup process.
     * @param status The status message to set.
     */
    setStatus(status: string): void {
        this.statusSignal.set(status);
    }

    /**
     * Marks the startup process as complete and resolves the startup promise.
     */
    completeStartup(): void {
        if (this.startupCompleted) {
            return;
        }

        this.startupCompleted = true;
        this.resolveStartup();
        this.updateLoadingState();
    }

    /**
     * Marks the loading process as finished and updates the loading signal.
     */
    finishLoading(): void {
        this.initialPageCompleted = true;
        this.updateLoadingState();
    }

    /**
     * Hides the loading screen after both startup and the initial page are complete.
     */
    updateLoadingState(): void {
        if (this.startupCompleted && this.initialPageCompleted) {
            this.loadingSignal.set(false);
        }
    }

    /**
     * Runs a startup task and logs an error message if it fails.
     * @param task The startup task to run.
     * @param errorMessage The error message to log if the task fails.
     * @param errorDetails Optional conversion for structured error logging.
     * @returns `true` if the task succeeded, otherwise `false`.
     */
    async runStartupTask(
        task: () => Promise<void>,
        errorMessage: string,
        errorDetails?: (error: unknown) => unknown,
    ): Promise<boolean> {
        try {
            await task();
            return true;
        } catch (error) {
            console.error(
                errorMessage,
                errorDetails ? errorDetails(error) : error,
            );
            return false;
        }
    }
}
