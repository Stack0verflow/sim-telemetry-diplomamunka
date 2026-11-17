import { HttpErrorResponse } from '@angular/common/http';
import { signal, WritableSignal } from '@angular/core';
import {
    ComponentFixture,
    fakeAsync,
    flushMicrotasks,
    TestBed,
} from '@angular/core/testing';
import { provideNoopAnimations } from '@angular/platform-browser/animations';
import { By } from '@angular/platform-browser';
import { provideRouter, Router } from '@angular/router';
import { MatDialog, MatDialogRef } from '@angular/material/dialog';
import { MatProgressBar } from '@angular/material/progress-bar';
import { of, throwError } from 'rxjs';
import { Game } from '../../shared/interfaces/Game';
import {
    LocalAiHealthCheckResult,
    LocalAiRuntimeInfo,
    LocalModelCatalogInfo,
    LocalModelInfo,
} from '../../shared/interfaces/LocalModel';
import {
    DEFAULT_USER_SETTINGS,
    User as UserModel,
    UserSettings,
} from '../../shared/interfaces/User';
import { Auth } from '../../shared/services/auth';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { LocalModel as LocalModelService } from '../../shared/services/local-model';
import { SessionSynchronization } from '../../shared/services/session-synchronization';
import { SetupSynchronization } from '../../shared/services/setup-synchronization';
import { Startup } from '../../shared/services/startup';
import { User } from '../../shared/services/user';
import { ConfirmDialog } from '../../shared/elements/confirm-dialog/confirm-dialog';
import { Settings } from './settings';

describe('Settings', () => {
    let authService: jasmine.SpyObj<Auth>;
    let commonService: jasmine.SpyObj<Common>;
    let gameService: jasmine.SpyObj<GameService>;
    let localModelService: jasmine.SpyObj<LocalModelService>;
    let localModelState: WritableSignal<LocalModelInfo | null>;
    let localModelCatalogState: WritableSignal<LocalModelCatalogInfo | null>;
    let localAiRuntimeState: WritableSignal<LocalAiRuntimeInfo | null>;
    let localAiTestInProgressState: WritableSignal<boolean>;
    let dialog: jasmine.SpyObj<MatDialog>;
    let dialogRef: jasmine.SpyObj<MatDialogRef<ConfirmDialog>>;
    let router: jasmine.SpyObj<Router>;
    let sessionSynchronization: jasmine.SpyObj<SessionSynchronization>;
    let setupSynchronization: jasmine.SpyObj<SetupSynchronization>;
    let startupService: jasmine.SpyObj<Startup>;
    let userService: jasmine.SpyObj<User>;
    let currentUserState: WritableSignal<UserModel | null>;
    let initialSettings: UserSettings;

    const authenticatedUser: UserModel = {
        id: 'user-1',
        username: 'Driver',
        email: 'driver@example.com',
        createdAt: '2026-01-01T00:00:00.000Z',
        updatedAt: '2026-01-01T00:00:00.000Z',
    };

    const installedGame: Game = {
        id: 'installed',
        name: 'Installed Game',
        abbreviation: 'IG',
        location: 'C:/Games/Installed',
        is_auto_detected: true,
    };
    const manualGame: Game = {
        id: 'manual',
        name: 'Manual Game',
        abbreviation: 'MG',
        is_auto_detected: false,
    };
    const notInstalledModel: LocalModelInfo = {
        model_id: 'qwen3.5-4b-q4-k-m',
        tier: 'balanced',
        display_name: 'Qwen3.5-4B',
        creator: 'Qwen / Alibaba Cloud',
        parameter_count: '4B',
        format: 'GGUF',
        quantization: 'Q4_K_M',
        license: 'Apache-2.0',
        source_url: 'https://example.com/model',
        artifact_url: 'https://example.com/artifact',
        license_url: 'https://example.com/license',
        source_revision: 'revision',
        sha256: 'checksum',
        expected_size_bytes: 2_707_513_696,
        installed_size_bytes: null,
        downloaded_bytes: 0,
        available_space_bytes: 10_000_000_000,
        install_directory:
            'C:\\AppData\\Sim Telemetry\\ai\\models\\qwen3.5-4b-q4-k-m',
        model_path:
            'C:\\AppData\\Sim Telemetry\\ai\\models\\qwen3.5-4b-q4-k-m\\Qwen3.5-4B-Q4_K_M.gguf',
        installed_at: null,
        status: 'not_installed',
    };
    const notInstalledCatalog: LocalModelCatalogInfo = {
        selected_model_id: notInstalledModel.model_id,
        install_base_directory: 'C:\\AppData\\Sim Telemetry',
        models: [notInstalledModel],
    };
    const lightweightModel: LocalModelInfo = {
        ...notInstalledModel,
        model_id: 'qwen3.5-2b-q4-k-m',
        tier: 'lightweight',
        display_name: 'Qwen3.5-2B',
        parameter_count: '2B',
        expected_size_bytes: 1_500_000_000,
        installed_size_bytes: 1_500_000_000,
        install_directory:
            'C:\\AppData\\Sim Telemetry\\ai\\models\\qwen3.5-2b-q4-k-m',
        status: 'installed',
    };
    const largeModel: LocalModelInfo = {
        ...notInstalledModel,
        model_id: 'qwen3.5-9b-q4-k-m',
        tier: 'large',
        display_name: 'Qwen3.5-9B',
        parameter_count: '9B',
        expected_size_bytes: 5_800_000_000,
        installed_size_bytes: 5_800_000_000,
        install_directory:
            'C:\\AppData\\Sim Telemetry\\ai\\models\\qwen3.5-9b-q4-k-m',
        status: 'installed',
    };
    const unloadedRuntime: LocalAiRuntimeInfo = {
        status: 'unloaded',
        modelId: notInstalledModel.model_id,
        modelRevision: notInstalledModel.source_revision,
        activeRequestId: null,
        queuedRequestCount: 0,
        loadedAt: null,
        lastUsedAt: null,
        hardwareAccelerationEnabled: true,
        computeBackend: null,
        computeDevice: null,
        error: null,
    };
    const successfulHealthCheck: LocalAiHealthCheckResult = {
        runtimeInfo: { ...unloadedRuntime, status: 'ready' },
        totalDurationMs: 1250,
        loadDurationMs: 1000,
        promptEvaluationDurationMs: 50,
        generationDurationMs: 250,
        promptTokens: 12,
        completionTokens: 1,
        tokensPerSecond: 4,
        computeBackend: 'cpu',
        computeDevice: null,
        samplingSeed: null,
        coldStart: true,
    };

    /**
     * Creates a synthetic input event with the given value.
     * @param value The value to set on the input event.
     * @returns A synthetic input event with the given value.
     */
    function getInputEvent(value: string): Event {
        return { target: { value } } as unknown as Event;
    }

    /**
     * Creates a new `Settings` component instance.
     * @returns A `Settings` component instance.
     */
    function createComponent(): Settings {
        return new Settings(
            commonService,
            authService,
            gameService,
            localModelService,
            sessionSynchronization,
            setupSynchronization,
            startupService,
            userService,
            router,
            dialog,
        );
    }

    /**
     * Populates the login form with valid credentials.
     *
     * @param component The settings component whose form should be populated.
     */
    function setValidLogin(component: Settings): void {
        const loginForm = (
            component as unknown as {
                loginForm: {
                    setValue(value: {
                        username: string;
                        password: string;
                    }): void;
                };
            }
        ).loginForm;

        loginForm.setValue({
            username: 'driver',
            password: 'password123',
        });
    }

    /**
     * Renders the `Settings` component.
     * @returns A promise that resolves to the component fixture for the `Settings` component.
     */
    async function renderComponent(): Promise<ComponentFixture<Settings>> {
        await TestBed.configureTestingModule({
            imports: [Settings],
            providers: [
                provideNoopAnimations(),
                provideRouter([]),
                { provide: Auth, useValue: authService },
                { provide: Common, useValue: commonService },
                { provide: GameService, useValue: gameService },
                { provide: LocalModelService, useValue: localModelService },
                {
                    provide: SessionSynchronization,
                    useValue: sessionSynchronization,
                },
                {
                    provide: SetupSynchronization,
                    useValue: setupSynchronization,
                },
                { provide: Startup, useValue: startupService },
                { provide: User, useValue: userService },
                { provide: MatDialog, useValue: dialog },
            ],
        }).compileComponents();

        const fixture = TestBed.createComponent(Settings);
        fixture.detectChanges();

        await fixture.whenStable();
        fixture.detectChanges();

        return fixture;
    }

    beforeEach(() => {
        initialSettings = { ...DEFAULT_USER_SETTINGS };
        currentUserState = signal<UserModel | null>(null);
        authService = jasmine.createSpyObj<Auth>('Auth', ['login', 'logout'], {
            currentUser: currentUserState.asReadonly(),
        });
        commonService = jasmine.createSpyObj<Common>('Common', [
            'openSnackBar',
        ]);
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
            'selectGameFolder',
            'updateGameLocation',
        ]);
        localModelState = signal<LocalModelInfo | null>(notInstalledModel);
        localModelCatalogState = signal<LocalModelCatalogInfo | null>(
            notInstalledCatalog,
        );
        localAiRuntimeState = signal<LocalAiRuntimeInfo | null>({
            ...unloadedRuntime,
            status: 'unavailable',
        });
        localAiTestInProgressState = signal(false);
        localModelService = jasmine.createSpyObj<LocalModelService>(
            'LocalModel',
            [
                'refreshModels',
                'refreshRuntimeInfo',
                'selectInstallationBase',
                'setInstallationBase',
                'selectModel',
                'install',
                'cancelInstallation',
                'uninstall',
                'testRuntime',
                'cancelAiRequest',
                'showInFolder',
                'openExternalUrl',
                'getErrorMessage',
            ],
            {
                modelCatalog: localModelCatalogState.asReadonly(),
                selectedModel: localModelState.asReadonly(),
                runtimeInfo: localAiRuntimeState.asReadonly(),
                runtimeTestInProgress: localAiTestInProgressState.asReadonly(),
            },
        );
        dialog = jasmine.createSpyObj<MatDialog>('MatDialog', ['open']);
        dialogRef = jasmine.createSpyObj<MatDialogRef<ConfirmDialog>>(
            'MatDialogRef',
            ['afterClosed'],
        );
        Object.defineProperty(dialogRef, 'componentRef', {
            value: {
                setInput: jasmine.createSpy('setInput'),
            },
        });
        dialogRef.afterClosed.and.returnValue(of(false));
        dialog.open.and.returnValue(dialogRef);
        sessionSynchronization = jasmine.createSpyObj<SessionSynchronization>(
            'SessionSynchronization',
            ['synchronizeAll'],
        );
        setupSynchronization = jasmine.createSpyObj<SetupSynchronization>(
            'SetupSynchronization',
            ['synchronizeAll'],
        );
        startupService = jasmine.createSpyObj<Startup>('Startup', [
            'setLaunchOnSystemStartup',
        ]);
        router = jasmine.createSpyObj<Router>('Router', ['navigate']);
        userService = jasmine.createSpyObj<User>('User', [
            'getSettings',
            'getGuestUsername',
            'getAllowedTrainingIntensities',
            'saveGuestUsername',
            'saveSettings',
        ]);

        gameService.getAllGames.and.resolveTo([installedGame, manualGame]);
        gameService.selectGameFolder.and.resolveTo(null);
        gameService.updateGameLocation.and.callFake((id, location) =>
            Promise.resolve({
                ...(id === installedGame.id ? installedGame : manualGame),
                location,
            }),
        );
        localModelService.refreshModels.and.resolveTo(notInstalledCatalog);
        localModelService.refreshRuntimeInfo.and.resolveTo(unloadedRuntime);
        localModelService.selectInstallationBase.and.resolveTo(null);
        localModelService.setInstallationBase.and.callFake(async (location) => {
            const updatedModel = {
                ...notInstalledModel,
                install_directory: `${location}\\ai\\models\\${notInstalledModel.model_id}`,
            };
            const updated = {
                ...notInstalledCatalog,
                install_base_directory: location,
                models: [updatedModel],
            };
            localModelState.set(updatedModel);
            localModelCatalogState.set(updated);
            return updated;
        });
        localModelService.selectModel.and.callFake(async (modelId) => {
            const current = localModelCatalogState();
            const updated = {
                ...(current ?? notInstalledCatalog),
                selected_model_id: modelId,
            };
            localModelCatalogState.set(updated);
            localModelState.set(
                updated.models.find((model) => model.model_id === modelId) ??
                    null,
            );
            return updated;
        });
        localModelService.install.and.resolveTo(notInstalledModel);
        localModelService.cancelInstallation.and.resolveTo(notInstalledModel);
        localModelService.uninstall.and.resolveTo(notInstalledModel);
        localModelService.testRuntime.and.resolveTo(successfulHealthCheck);
        localModelService.cancelAiRequest.and.resolveTo(unloadedRuntime);
        localModelService.showInFolder.and.resolveTo();
        localModelService.openExternalUrl.and.resolveTo();
        localModelService.getErrorMessage.and.callFake((error, fallback) => {
            if (
                error &&
                typeof error === 'object' &&
                'message' in error &&
                typeof error.message === 'string' &&
                error.message
            ) {
                return error.message;
            }
            return typeof error === 'string' ? error : fallback;
        });
        sessionSynchronization.synchronizeAll.and.resolveTo();
        setupSynchronization.synchronizeAll.and.resolveTo();
        startupService.setLaunchOnSystemStartup.and.resolveTo();
        authService.login.and.callFake(() => {
            currentUserState.set(authenticatedUser);
            return of(authenticatedUser);
        });
        authService.logout.and.callFake(() => {
            currentUserState.set(null);
            return of(void 0);
        });
        router.navigate.and.resolveTo(true);
        userService.getSettings.and.callFake(() => initialSettings);
        userService.getGuestUsername.and.returnValue('Guest Driver');
        userService.getAllowedTrainingIntensities.and.returnValue([
            'light',
            'medium',
            'intense',
            'dev',
        ]);
    });

    it('copies persisted user state into editable settings', () => {
        const component = createComponent();

        expect(component.settings).toEqual(initialSettings);
        expect(component.settings).not.toBe(initialSettings);
        expect(component.savedSettings).toEqual(initialSettings);
        expect(component.savedSettings).not.toBe(initialSettings);
        expect(component.guestUsername).toBe('Guest Driver');
        expect(component.trainingPlanIntensityOptions).toEqual([
            'light',
            'medium',
            'intense',
            'dev',
        ]);
        expect(component.developerToolsEnabled).toBeTrue();
    });

    it('renders the authenticated profile and hides guest actions', async () => {
        currentUserState.set(authenticatedUser);

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;
        const profilePicture = element.querySelector<HTMLImageElement>(
            '.account-profile-picture',
        );

        expect(profilePicture).not.toBeNull();
        expect(profilePicture?.getAttribute('width')).toBe('100');
        expect(profilePicture?.getAttribute('height')).toBe('100');
        expect(element.textContent).toContain(authenticatedUser.username);
        expect(element.textContent).toContain(authenticatedUser.email);
        expect(element.textContent).toContain('Auto sync sessions');
        expect(element.textContent).toContain('Synced session visibility');
        expect(element.querySelector('#account-sync')).not.toBeNull();
        expect(element.querySelector('.logout-button')).not.toBeNull();
        expect(element.querySelector('.auth-form')).toBeNull();
        expect(element.querySelector('.start-action-button')).toBeNull();
        expect(
            element.querySelector('.start-action-secondary-button'),
        ).toBeNull();
    });

    it('shows the selected session synchronization mode when enabled', async () => {
        currentUserState.set(authenticatedUser);
        initialSettings = {
            ...initialSettings,
            auto_sync_sessions: true,
            session_sync_mode: 'startup_only',
        };

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;

        expect(element.textContent).toContain('Session sync mode');
        expect(element.textContent).toContain('On startup only');
    });

    it('renders login and guest username actions for guests', async () => {
        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;

        expect(element.querySelector('.account-profile')).toBeNull();
        expect(element.querySelector('#account-sync')).not.toBeNull();
        expect(element.querySelector('.logout-button')).toBeNull();
        expect(element.querySelector('.start-action-button')).not.toBeNull();
        expect(
            element.querySelector('.start-action-secondary-button'),
        ).not.toBeNull();
        expect(element.textContent).toContain('Log in to your profile');
        expect(element.textContent).toContain('Edit guest username');
    });

    it('logs out and exposes the guest state', () => {
        currentUserState.set(authenticatedUser);
        const component = createComponent();

        component.logout();

        expect(authService.logout).toHaveBeenCalled();
        expect(component.currentUser()).toBeNull();
    });

    it('preserves the user and reports logout errors', () => {
        currentUserState.set(authenticatedUser);
        authService.logout.and.returnValue(
            throwError(
                () =>
                    new HttpErrorResponse({
                        status: 500,
                        error: {
                            error: {
                                code: 'logout_failed',
                                message: 'Could not log out',
                            },
                        },
                    }),
            ),
        );
        spyOn(console, 'error');
        const component = createComponent();

        component.logout();

        expect(component.currentUser()).toBe(authenticatedUser);
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Could not log out',
            'error',
        );

        authService.logout.and.returnValue(
            throwError(() => new HttpErrorResponse({ status: 500 })),
        );
        component.logout();

        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Logout failed',
            'error',
        );
    });

    it('synchronizes after login using persisted settings before navigating', fakeAsync(() => {
        const synchronizationOrder: string[] = [];
        initialSettings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_setups: true,
            synced_setup_visibility: 'public',
            auto_sync_sessions: true,
            session_sync_mode: 'startup_only',
            synced_session_visibility: 'public',
        };
        setupSynchronization.synchronizeAll.and.callFake(async () => {
            synchronizationOrder.push('setups');
        });
        sessionSynchronization.synchronizeAll.and.callFake(async () => {
            synchronizationOrder.push('sessions');
        });
        const component = createComponent();
        component.settings.auto_sync_setups = false;
        component.settings.synced_setup_visibility = 'private';
        component.settings.auto_sync_sessions = false;
        component.settings.synced_session_visibility = 'private';

        setValidLogin(component);
        component.login();

        expect(router.navigate).not.toHaveBeenCalled();

        flushMicrotasks();

        expect(setupSynchronization.synchronizeAll).toHaveBeenCalledOnceWith(
            'public',
        );
        expect(sessionSynchronization.synchronizeAll).toHaveBeenCalledOnceWith(
            'public',
        );
        expect(synchronizationOrder).toEqual(['setups', 'sessions']);
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Login successful',
            'success',
        );
        expect(router.navigate).toHaveBeenCalledOnceWith(['/dashboard']);
    }));

    it('skips synchronization after login when persisted auto-sync is disabled', () => {
        const component = createComponent();

        setValidLogin(component);
        component.login();

        expect(setupSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(sessionSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Login successful',
            'success',
        );
        expect(router.navigate).toHaveBeenCalledOnceWith(['/dashboard']);
    });

    it('reports post-login synchronization failures and still navigates', fakeAsync(() => {
        const error = new Error('Server unavailable');
        initialSettings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_setups: true,
            auto_sync_sessions: true,
        };

        setupSynchronization.synchronizeAll.and.rejectWith(error);
        spyOn(console, 'error');
        const component = createComponent();

        setValidLogin(component);
        component.login();

        flushMicrotasks();

        expect(component.currentUser()).toBe(authenticatedUser);
        expect(console.error).toHaveBeenCalledWith(
            'Failed to synchronize setups after login:',
            {
                event: 'setup_synchronization_failed',
                trigger: 'post-login',
                kind: 'application',
                status: null,
                code: null,
                field: null,
                message: 'Server unavailable',
            },
        );
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Login succeeded, but setup synchronization failed: Server unavailable',
            'error',
        );
        expect(commonService.openSnackBar).not.toHaveBeenCalledWith(
            'Login successful',
            'success',
        );
        expect(sessionSynchronization.synchronizeAll).toHaveBeenCalledOnceWith(
            'private',
        );
        expect(router.navigate).toHaveBeenCalledOnceWith(['/dashboard']);
    }));

    it('reports a post-login session synchronization failure separately', fakeAsync(() => {
        const error = new Error('Session server unavailable');
        initialSettings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_sessions: true,
        };

        sessionSynchronization.synchronizeAll.and.rejectWith(error);
        spyOn(console, 'error');
        const component = createComponent();

        setValidLogin(component);
        component.login();

        flushMicrotasks();

        expect(console.error).toHaveBeenCalledWith(
            'Failed to synchronize sessions after login:',
            {
                event: 'session_synchronization_failed',
                trigger: 'post-login',
                kind: 'application',
                status: null,
                code: null,
                field: null,
                message: 'Session server unavailable',
            },
        );
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Login succeeded, but session synchronization failed: Session server unavailable',
            'error',
        );
        expect(router.navigate).toHaveBeenCalledOnceWith(['/dashboard']);
    }));

    it('stays on Settings when post-login session synchronization expires authentication', fakeAsync(() => {
        const error = new HttpErrorResponse({
            status: 401,
            error: {
                error: {
                    code: 'UNAUTHENTICATED',
                    message: 'Authentication required',
                },
            },
        });
        initialSettings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_sessions: true,
        };

        sessionSynchronization.synchronizeAll.and.callFake(() => {
            currentUserState.set(null);
            return Promise.reject(error);
        });
        spyOn(console, 'error');
        const component = createComponent();

        setValidLogin(component);
        component.login();

        flushMicrotasks();

        expect(component.currentUser()).toBeNull();
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Your session has expired. Please log in again.',
            'error',
        );
        expect(router.navigate).not.toHaveBeenCalled();
    }));

    it('clears an expired post-login session and stays on Settings', fakeAsync(() => {
        const error = new HttpErrorResponse({
            status: 401,
            error: {
                error: {
                    code: 'UNAUTHENTICATED',
                    message: 'Authentication required',
                },
            },
        });
        initialSettings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_setups: true,
        };

        setupSynchronization.synchronizeAll.and.callFake(() => {
            currentUserState.set(null);
            return Promise.reject(error);
        });
        spyOn(console, 'error');
        const component = createComponent();

        setValidLogin(component);
        component.login();

        flushMicrotasks();

        expect(component.currentUser()).toBeNull();
        expect(sessionSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Your session has expired. Please log in again.',
            'error',
        );
        expect(router.navigate).not.toHaveBeenCalled();
    }));

    it('does not synchronize or navigate when authentication fails', () => {
        const httpError = new HttpErrorResponse({
            status: 401,
            error: {
                error: {
                    code: 'INVALID_CREDENTIALS',
                    message: 'Invalid credentials',
                },
            },
        });
        initialSettings = {
            ...DEFAULT_USER_SETTINGS,
            auto_sync_setups: true,
        };

        authService.login.and.returnValue(throwError(() => httpError));
        spyOn(console, 'error');
        const component = createComponent();

        setValidLogin(component);
        component.login();

        expect(setupSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(sessionSynchronization.synchronizeAll).not.toHaveBeenCalled();
        expect(router.navigate).not.toHaveBeenCalled();
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Invalid credentials',
            'error',
        );
    });

    it('starts loading on initialization and loads games', async () => {
        const component = createComponent();

        const load = spyOn(component, 'loadInitialData').and.resolveTo();

        component.ngOnInit();

        expect(load).toHaveBeenCalled();

        load.and.callThrough();
        await component.loadInitialData();

        expect(component.games).toEqual([installedGame, manualGame]);
        expect(localModelService.refreshModels).toHaveBeenCalled();
        expect(localModelService.refreshRuntimeInfo).toHaveBeenCalled();
    });

    it('renders local model information and installation controls', async () => {
        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;

        expect(element.querySelector('#local-llm-model')).not.toBeNull();
        expect(element.textContent).toContain('Qwen3.5-4B');
        expect(element.textContent).toContain('Q4_K_M');
        expect(element.textContent).toContain('Apache-2.0');
        expect(element.textContent).toContain('Install');
        expect(element.textContent).toContain(
            notInstalledModel.install_directory,
        );
        expect(
            element.querySelector<HTMLInputElement>(
                '#local-model-installation-base',
            )?.value,
        ).toBe(notInstalledCatalog.install_base_directory);
    });

    it('renders the complete catalogue with accessible model selection controls', async () => {
        localModelCatalogState.set({
            ...notInstalledCatalog,
            models: [lightweightModel, notInstalledModel, largeModel],
        });

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;
        const cards =
            element.querySelectorAll<HTMLElement>('.local-model-card');
        const radios = element.querySelectorAll<HTMLInputElement>(
            'input[name="selected-local-model"]',
        );

        expect(cards.length).toBe(3);
        expect(radios.length).toBe(3);
        expect(element.textContent).toContain('Lightweight');
        expect(element.textContent).toContain('Balanced');
        expect(element.textContent).toContain('Higher quality');
        expect(element.textContent).toContain(
            'Runtime memory requirements exceed the download size',
        );
        expect(
            element.querySelector(
                `[data-model-id="${notInstalledModel.model_id}"] .local-model-selected-badge`,
            )?.textContent,
        ).toContain('Selected');
        expect(
            element.querySelector<HTMLInputElement>(
                `input[aria-label="Select ${notInstalledModel.display_name}"]`,
            )?.disabled,
        ).toBeTrue();
        expect(
            element.querySelector<HTMLInputElement>(
                `input[aria-label="Select ${largeModel.display_name}"]`,
            )?.disabled,
        ).toBeFalse();
    });

    it('selects only installed models while the runtime is idle', async () => {
        localModelCatalogState.set({
            ...notInstalledCatalog,
            models: [lightweightModel, notInstalledModel, largeModel],
        });
        const component = createComponent();

        expect(
            component.isLocalModelSelectionDisabled(notInstalledModel),
        ).toBeTrue();
        expect(component.isLocalModelSelectionDisabled(largeModel)).toBeFalse();

        await component.selectLocalModel(largeModel);

        expect(localModelService.selectModel).toHaveBeenCalledOnceWith(
            largeModel.model_id,
        );
        expect(localModelState()?.model_id).toBe(largeModel.model_id);

        localAiRuntimeState.set({
            ...unloadedRuntime,
            queuedRequestCount: 1,
        });
        expect(
            component.isLocalModelSelectionDisabled(lightweightModel),
        ).toBeTrue();
    });

    it('keeps the selected installed model checked while idle and locks every selection while busy', async () => {
        const installedBalancedModel: LocalModelInfo = {
            ...notInstalledModel,
            status: 'installed',
            installed_size_bytes: notInstalledModel.expected_size_bytes,
        };
        localModelState.set(installedBalancedModel);
        localModelCatalogState.set({
            ...notInstalledCatalog,
            models: [lightweightModel, installedBalancedModel, largeModel],
        });
        localAiRuntimeState.set(unloadedRuntime);

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;
        const selectedRadio = element.querySelector<HTMLInputElement>(
            `input[aria-label="Select ${installedBalancedModel.display_name}"]`,
        );
        const idleRadios = Array.from(
            element.querySelectorAll<HTMLInputElement>(
                'input[name="selected-local-model"]',
            ),
        );

        expect(selectedRadio?.checked).toBeTrue();
        expect(idleRadios.every((radio) => !radio.disabled)).toBeTrue();

        localAiRuntimeState.set({
            ...unloadedRuntime,
            queuedRequestCount: 1,
        });
        fixture.detectChanges();

        expect(idleRadios.every((radio) => radio.disabled)).toBeTrue();
    });

    it('shows selection errors and restores the previously selected radio', async () => {
        const installedBalancedModel: LocalModelInfo = {
            ...notInstalledModel,
            status: 'installed',
            installed_size_bytes: notInstalledModel.expected_size_bytes,
        };
        localModelState.set(installedBalancedModel);
        localModelCatalogState.set({
            ...notInstalledCatalog,
            models: [lightweightModel, installedBalancedModel, largeModel],
        });
        localAiRuntimeState.set(unloadedRuntime);
        localModelService.selectModel.and.rejectWith({
            code: 'runtime_busy',
            message: 'The local AI runtime is busy',
        });

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;
        const previousRadio = element.querySelector<HTMLInputElement>(
            `input[aria-label="Select ${installedBalancedModel.display_name}"]`,
        )!;
        const targetRadio = element.querySelector<HTMLInputElement>(
            `input[aria-label="Select ${largeModel.display_name}"]`,
        )!;
        targetRadio.checked = true;

        await fixture.componentInstance.selectLocalModel(
            largeModel,
            targetRadio,
        );
        fixture.detectChanges();

        expect(localModelService.selectModel).toHaveBeenCalledOnceWith(
            largeModel.model_id,
        );
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'The local AI runtime is busy',
            'error',
        );
        expect(fixture.componentInstance.localModelSelectionInProgress()).toBe(
            null,
        );
        expect(localModelState()?.model_id).toBe(
            installedBalancedModel.model_id,
        );
        expect(previousRadio.checked).toBeTrue();
        expect(targetRadio.checked).toBeFalse();
        expect(
            element.querySelector(
                `[data-model-id="${installedBalancedModel.model_id}"] .local-model-selected-badge`,
            ),
        ).not.toBeNull();
        expect(
            element.querySelector(
                `[data-model-id="${largeModel.model_id}"] .local-model-selected-badge`,
            ),
        ).toBeNull();
    });

    it('shows download progress only on the affected model card', async () => {
        const downloadingLargeModel: LocalModelInfo = {
            ...largeModel,
            status: 'downloading',
            downloaded_bytes: largeModel.expected_size_bytes / 2,
        };
        localModelCatalogState.set({
            ...notInstalledCatalog,
            models: [
                lightweightModel,
                notInstalledModel,
                downloadingLargeModel,
            ],
        });

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;
        const lightweightCard = element.querySelector(
            `[data-model-id="${lightweightModel.model_id}"]`,
        );
        const largeCard = element.querySelector(
            `[data-model-id="${largeModel.model_id}"]`,
        );

        expect(lightweightCard?.querySelector('mat-progress-bar')).toBeNull();
        expect(largeCard?.querySelector('mat-progress-bar')).not.toBeNull();
        expect(
            largeCard
                ?.querySelector('mat-progress-bar')
                ?.getAttribute('aria-label'),
        ).toBe(`${largeModel.display_name} download progress`);
        expect(
            fixture.componentInstance.getLocalModelProgress(
                downloadingLargeModel,
            ),
        ).toBe(50);

        localModelCatalogState.set({
            ...notInstalledCatalog,
            models: [
                lightweightModel,
                notInstalledModel,
                { ...downloadingLargeModel, status: 'verifying' },
            ],
        });
        fixture.detectChanges();

        const progressBar = fixture.debugElement.query(
            By.directive(MatProgressBar),
        ).componentInstance as MatProgressBar;
        expect(progressBar.mode).toBe('indeterminate');
    });

    it('shows runtime information only for the selected model', async () => {
        localModelState.set(lightweightModel);
        localModelCatalogState.set({
            ...notInstalledCatalog,
            selected_model_id: lightweightModel.model_id,
            models: [lightweightModel, notInstalledModel, largeModel],
        });
        localAiRuntimeState.set({
            ...unloadedRuntime,
            modelId: lightweightModel.model_id,
        });

        const fixture = await renderComponent();
        const runtime = fixture.nativeElement.querySelector(
            '.local-ai-runtime',
        ) as HTMLElement;

        expect(runtime).not.toBeNull();
        expect(runtime.textContent).toContain(lightweightModel.display_name);
        expect(runtime.textContent).not.toContain(largeModel.display_name);
    });

    it('selects and persists a local model installation base', async () => {
        localModelService.selectInstallationBase.and.resolveTo(
            'D:\\AI Storage',
        );
        const component = createComponent();

        await component.selectLocalModelInstallationFolder();

        expect(
            localModelService.selectInstallationBase,
        ).toHaveBeenCalledOnceWith(notInstalledCatalog.install_base_directory);
        expect(localModelService.setInstallationBase).toHaveBeenCalledOnceWith(
            'D:\\AI Storage',
        );
        expect(localModelState()?.install_directory).toBe(
            `D:\\AI Storage\\ai\\models\\${notInstalledModel.model_id}`,
        );
    });

    it('locks model location changes while model files exist', async () => {
        const partialModel: LocalModelInfo = {
            ...notInstalledModel,
            status: 'partial',
        };
        localModelState.set(partialModel);
        localModelCatalogState.set({
            ...notInstalledCatalog,
            models: [partialModel],
        });
        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;

        expect(
            element.querySelector<HTMLInputElement>(
                '#local-model-installation-base',
            )?.disabled,
        ).toBeTrue();
        expect(
            element.querySelector<HTMLButtonElement>(
                '.local-model-folder-picker-button',
            )?.disabled,
        ).toBeTrue();

        await fixture.componentInstance.selectLocalModelInstallationFolder();
        expect(localModelService.selectInstallationBase).not.toHaveBeenCalled();
    });

    it('shows a retry action when model information fails to load and recovers', async () => {
        localModelState.set(null);
        localModelService.refreshModels.and.rejectWith({
            code: 'path_unavailable',
            message: 'Model path is unavailable',
        });

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;
        const retryButton = element.querySelector<HTMLButtonElement>(
            '.local-model-retry-button',
        );

        expect(element.textContent).toContain(
            'Local model information could not be loaded.',
        );
        expect(element.textContent).not.toContain(
            'Loading local model information',
        );
        expect(retryButton).not.toBeNull();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Model path is unavailable',
            'error',
        );

        localModelService.refreshModels.and.callFake(async () => {
            localModelState.set(notInstalledModel);
            return notInstalledCatalog;
        });

        retryButton!.click();
        await fixture.whenStable();
        fixture.detectChanges();

        expect(localModelService.refreshModels).toHaveBeenCalledTimes(2);
        expect(element.textContent).toContain('Qwen3.5-4B');
        expect(element.textContent).not.toContain(
            'Local model information could not be loaded.',
        );
    });

    it('keeps installation information visible when runtime status loading fails', async () => {
        localModelService.refreshRuntimeInfo.and.rejectWith({
            code: 'engine_unavailable',
            message: 'Runtime status is unavailable',
            retryable: true,
        });

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;

        expect(element.textContent).toContain('Qwen3.5-4B');
        expect(element.textContent).toContain('Install');
        expect(element.textContent).not.toContain(
            'Local model information could not be loaded.',
        );
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Runtime status is unavailable',
            'error',
        );
    });

    it('installs and cancels local model operations', async () => {
        const component = createComponent();

        await component.installLocalModel();
        await component.cancelLocalModelInstallation();

        expect(localModelService.install).toHaveBeenCalledOnceWith(
            notInstalledModel.model_id,
        );
        expect(localModelService.cancelInstallation).toHaveBeenCalledOnceWith(
            notInstalledModel.model_id,
        );
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Qwen3.5-4B installed',
            'success',
        );
    });

    it('reports structured model installation failures but ignores cancellation', async () => {
        const component = createComponent();

        localModelService.install.and.rejectWith({
            code: 'checksum_mismatch',
            message: 'Integrity check failed',
        });
        await component.installLocalModel();

        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Integrity check failed',
            'error',
        );

        commonService.openSnackBar.calls.reset();
        localModelService.install.and.rejectWith({
            code: 'cancelled',
            message: 'Cancelled',
        });
        await component.installLocalModel();

        expect(commonService.openSnackBar).not.toHaveBeenCalled();
    });

    it('confirms and uninstalls an installed model', async () => {
        localModelState.set({
            ...notInstalledModel,
            status: 'installed',
            installed_size_bytes: notInstalledModel.expected_size_bytes,
            installed_at: '2026-10-25T12:00:00Z',
        });
        dialogRef.afterClosed.and.returnValue(of(true));
        const component = createComponent();

        await component.confirmLocalModelRemoval();

        expect(dialog.open).toHaveBeenCalled();
        expect(dialogRef.componentRef?.setInput).toHaveBeenCalledWith(
            'description',
            jasmine.stringContaining('This is the selected model'),
        );
        expect(localModelService.uninstall).toHaveBeenCalledOnceWith(
            notInstalledModel.model_id,
        );
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Qwen3.5-4B uninstalled',
            'success',
        );
    });

    it('leaves model files untouched when uninstall confirmation is dismissed', async () => {
        localModelState.set({
            ...notInstalledModel,
            status: 'installed',
            installed_size_bytes: notInstalledModel.expected_size_bytes,
        });
        dialogRef.afterClosed.and.returnValue(of(false));
        const component = createComponent();

        await component.confirmLocalModelRemoval();

        expect(dialog.open).toHaveBeenCalled();
        expect(localModelService.uninstall).not.toHaveBeenCalled();
        expect(commonService.openSnackBar).not.toHaveBeenCalled();
    });

    it('derives model status, progress and readable sizes', () => {
        localModelState.set({
            ...notInstalledModel,
            status: 'downloading',
            downloaded_bytes: notInstalledModel.expected_size_bytes / 2,
        });
        const component = createComponent();

        expect(component.isLocalModelBusy()).toBeTrue();
        expect(component.getLocalModelStatusText()).toBe('Downloading');
        expect(component.getLocalModelProgress()).toBe(50);
        expect(component.formatBytes(2_707_513_696)).toBe('2.71 GB');
        expect(component.formatBytes(null)).toBe('Unknown');
    });

    it('renders and runs the health check only for an installed model', async () => {
        localModelState.set({
            ...notInstalledModel,
            status: 'installed',
            installed_size_bytes: notInstalledModel.expected_size_bytes,
        });
        localAiRuntimeState.set(unloadedRuntime);

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;
        expect(element.textContent).toContain('Runtime status');
        expect(element.textContent).toContain('Test model');

        await fixture.componentInstance.testLocalAiRuntime();
        fixture.detectChanges();

        expect(localModelService.testRuntime).toHaveBeenCalledOnceWith();
        expect(element.textContent).toContain('Test passed in 1.25s');
    });

    it('renders the hardware acceleration setting and reports active compute', async () => {
        localAiRuntimeState.set({
            ...unloadedRuntime,
            computeBackend: 'vulkan',
            computeDevice: 'NVIDIA GeForce GTX 1050 Ti',
        });

        const fixture = await renderComponent();
        const element = fixture.nativeElement as HTMLElement;

        expect(element.textContent).toContain('Hardware acceleration');
        expect(element.textContent).toContain(
            'Falls back to CPU when Vulkan or Metal is unavailable.',
        );
        expect(fixture.componentInstance.getLocalAiComputeText()).toBe(
            'Vulkan · NVIDIA GeForce GTX 1050 Ti',
        );
    });

    it('requires a restart only after a changed acceleration setting is saved', async () => {
        localAiRuntimeState.set(unloadedRuntime);
        const component = createComponent();

        component.updateSetting('enable_hardware_acceleration', false);
        expect(component.isHardwareAccelerationRestartRequired()).toBeFalse();

        await component.saveSettings();

        expect(component.isHardwareAccelerationRestartRequired()).toBeTrue();
        expect(userService.saveSettings).toHaveBeenCalledWith(
            jasmine.objectContaining({ enable_hardware_acceleration: false }),
        );
        expect(localModelService.refreshRuntimeInfo).not.toHaveBeenCalled();
    });

    it('shows runtime health-check failures and disables conflicting tests', async () => {
        localModelState.set({
            ...notInstalledModel,
            status: 'installed',
            installed_size_bytes: notInstalledModel.expected_size_bytes,
        });
        localAiRuntimeState.set({
            ...unloadedRuntime,
            status: 'generating',
            activeRequestId: 'request-1',
        });
        const component = createComponent();

        expect(component.isLocalAiTestDisabled()).toBeTrue();

        localAiRuntimeState.set(unloadedRuntime);
        localModelService.testRuntime.and.rejectWith({
            code: 'health_check_timeout',
            message: 'The local AI health check timed out.',
            retryable: true,
        });
        await component.testLocalAiRuntime();

        expect(component.localAiHealthCheckError()).toBe(
            'The local AI health check timed out.',
        );
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'The local AI health check timed out.',
            'error',
        );
    });

    it('separates installed and uninstalled games', () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        expect(component.getInstalledGames()).toEqual([installedGame]);
        expect(component.getNotInstalledGames()).toEqual([manualGame]);
        expect(component.getNotInstalledGameNames()).toEqual(['Manual Game']);
    });

    it('opens, updates and closes the manual game form', () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        component.openManualGameForm();
        component.selectManualGame('missing');

        expect(component.selectedManualGameId).toBeNull();

        component.selectManualGame(manualGame.id);
        component.updateManualGameLocation(getInputEvent(' D:/Games/Manual '));

        expect(component.showManualGameForm).toBeTrue();
        expect(component.selectedManualGameId).toBe(manualGame.id);
        expect(component.getSelectedManualGameName()).toBe('Manual Game');
        expect(component.canAddManualGame()).toBeTrue();

        component.closeManualGameForm();

        expect(component.showManualGameForm).toBeFalse();
        expect(component.selectedManualGameId).toBeNull();
        expect(component.manualGameLocation).toBe('');
        expect(component.getSelectedManualGameName()).toBeNull();
        expect(component.canAddManualGame()).toBeFalse();
    });

    it('updates and immediately persists the guest username', () => {
        const component = createComponent();

        component.updateGuestUsername(getInputEvent('New Driver'));

        expect(component.guestUsername).toBe('New Driver');
        expect(userService.saveGuestUsername).toHaveBeenCalledWith(
            'New Driver',
        );
    });

    it('selects and persists a new folder for an installed game', async () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        gameService.selectGameFolder.and.resolveTo('D:/Installed');
        spyOn(component, 'persistGameLocation').and.callThrough();

        await component.selectInstalledGameFolder(installedGame);

        expect(gameService.selectGameFolder).toHaveBeenCalledWith(
            installedGame.location,
        );
        expect(component.persistGameLocation).toHaveBeenCalledWith(
            installedGame.id,
            'D:/Installed',
        );
        expect(component.games[0].location).toBe('D:/Installed');
    });

    it('handles cancelled and failed installed game folder selection', async () => {
        const component = createComponent();

        spyOn(component, 'persistGameLocation').and.resolveTo(true);
        spyOn(component, 'showGameLocationError');

        await component.selectInstalledGameFolder(installedGame);
        expect(component.persistGameLocation).not.toHaveBeenCalled();

        gameService.selectGameFolder.and.rejectWith('Folder denied');
        await component.selectInstalledGameFolder(installedGame);

        expect(component.showGameLocationError).toHaveBeenCalledWith(
            'Folder denied',
        );
    });

    it('keeps the old installed location when persistence fails', async () => {
        const component = createComponent();
        const input = { value: 'D:/Invalid' };

        spyOn(component, 'persistGameLocation').and.resolveTo(false);

        await component.updateInstalledGameLocation(installedGame, {
            target: input,
        } as unknown as Event);

        expect(component.persistGameLocation).toHaveBeenCalledWith(
            installedGame.id,
            'D:/Invalid',
        );
        expect(input.value).toBe(installedGame.location!);

        component.persistGameLocation = jasmine
            .createSpy('persistGameLocation')
            .and.resolveTo(true);
        input.value = 'E:/Valid';
        await component.updateInstalledGameLocation(installedGame, {
            target: input,
        } as unknown as Event);

        expect(input.value).toBe('E:/Valid');
    });

    it('selects a manual folder using the current location as its default', async () => {
        const component = createComponent();
        component.manualGameLocation = 'C:/Current';

        gameService.selectGameFolder.and.resolveTo('D:/Selected');
        await component.selectManualGameFolder();

        expect(gameService.selectGameFolder).toHaveBeenCalledWith('C:/Current');
        expect(component.manualGameLocation).toBe('D:/Selected');

        component.manualGameLocation = '';
        gameService.selectGameFolder.and.resolveTo(null);
        await component.selectManualGameFolder();

        expect(gameService.selectGameFolder).toHaveBeenCalledWith(undefined);
        expect(component.manualGameLocation).toBe('');
    });

    it('reports manual folder selection errors', async () => {
        const component = createComponent();

        gameService.selectGameFolder.and.rejectWith(new Error('bad folder'));
        spyOn(component, 'showGameLocationError');

        await component.selectManualGameFolder();

        expect(component.showGameLocationError).toHaveBeenCalled();
    });

    it('adds a valid manual game and closes the form', async () => {
        const component = createComponent();
        component.games = [manualGame];

        component.openManualGameForm();
        component.selectedManualGameId = manualGame.id;
        component.manualGameLocation = 'D:/Manual';

        spyOn(component, 'persistGameLocation').and.resolveTo(true);
        spyOn(component, 'closeManualGameForm').and.callThrough();

        await component.addManualGame();

        expect(component.persistGameLocation).toHaveBeenCalledWith(
            manualGame.id,
            'D:/Manual',
        );
        expect(component.closeManualGameForm).toHaveBeenCalled();
        expect(component.showManualGameForm).toBeFalse();
    });

    it('does not add incomplete or unsuccessfully persisted manual games', async () => {
        const component = createComponent();

        const persist = spyOn(component, 'persistGameLocation').and.resolveTo(
            false,
        );
        spyOn(component, 'closeManualGameForm');

        await component.addManualGame();

        component.selectedManualGameId = manualGame.id;
        component.manualGameLocation = '   ';
        await component.addManualGame();

        expect(persist).not.toHaveBeenCalled();

        component.manualGameLocation = 'D:/Invalid';
        await component.addManualGame();

        expect(persist).toHaveBeenCalled();
        expect(component.closeManualGameForm).not.toHaveBeenCalled();
    });

    it('persists a game location and replaces only the updated game', async () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        const result = await component.persistGameLocation(
            manualGame.id,
            'D:/Manual',
        );

        expect(result).toBeTrue();
        expect(component.games[0]).toBe(installedGame);
        expect(component.games[1].location).toBe('D:/Manual');
    });

    it('reports persistence failures and preserves games', async () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        gameService.updateGameLocation.and.rejectWith('Invalid executable');

        expect(
            await component.persistGameLocation(manualGame.id, 'bad'),
        ).toBeFalse();
        expect(component.games).toEqual([installedGame, manualGame]);
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Invalid executable',
            'error',
        );

        component.showGameLocationError(new Error('unknown'));
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'The selected game folder is not valid',
            'error',
        );
    });

    it('returns sampling-rate labels and the selected display text', () => {
        const component = createComponent();

        expect(component.getSamplingRateOptionTexts()).toBe(
            component.samplingRateOptionTexts,
        );
        expect(component.getDefaultSamplingRateText()).toBe('Medium (100 Hz)');

        component.samplingRateOptionTexts = [];
        expect(component.getDefaultSamplingRateText()).toBe('');
    });

    it('updates valid selector settings and rejects invalid values', () => {
        const component = createComponent();

        spyOn(component, 'updateSetting').and.callThrough();

        component.updateUnit('imperial');
        component.updateUnit('invalid');
        component.updateLanguage('english');
        component.updateLanguage('invalid');
        component.updateSamplingRate('High (200 Hz)');
        component.samplingRateOptions = [];
        component.updateSamplingRate('invalid');
        component.updateCoachingStyle('analytical');
        component.updateCoachingStyle('invalid');
        component.updateFeedbackDetail('detailed');
        component.updateFeedbackDetail('invalid');
        component.updateTrainingPlanIntensity('intense');
        component.updateTrainingPlanIntensity('invalid');
        component.updateSessionSyncMode('On startup only');
        component.updateSessionSyncMode('invalid');
        component.updateSessionVisibility('public');
        component.updateSessionVisibility('invalid');

        expect(component.settings.unit).toBe('imperial');
        expect(component.settings.default_sampling_rate).toBe('high');
        expect(component.settings.coaching_style).toBe('analytical');
        expect(component.settings.feedback_detail_level).toBe('detailed');
        expect(component.settings.training_plan_intensity).toBe('intense');
        expect(component.settings.session_sync_mode).toBe('startup_only');
        expect(component.settings.synced_session_visibility).toBe('public');
        expect(component.updateSetting).toHaveBeenCalledTimes(8);
        expect(component.hasUnsavedChanges).toBeTrue();
    });

    it('maps persisted session synchronization modes to display text', () => {
        const component = createComponent();

        expect(component.getSessionSyncModeText()).toBe('After each session');

        component.settings.session_sync_mode = 'startup_only';
        expect(component.getSessionSyncModeText()).toBe('On startup only');

        component.sessionSyncModeOptions = [];
        expect(component.getSessionSyncModeText()).toBe('');
    });

    it('validates every selector value type', () => {
        const component = createComponent();

        expect(component.isUnit('metric')).toBeTrue();
        expect(component.isUnit('bad')).toBeFalse();
        expect(component.isLanguage('english')).toBeTrue();
        expect(component.isLanguage('bad')).toBeFalse();
        expect(component.isSamplingRate('low')).toBeTrue();
        expect(component.isSamplingRate('bad')).toBeFalse();
        expect(component.isCoachingStyle('balanced')).toBeTrue();
        expect(component.isCoachingStyle('bad')).toBeFalse();
        expect(component.isFeedbackDetail('brief')).toBeTrue();
        expect(component.isFeedbackDetail('bad')).toBeFalse();
        expect(component.isTrainingPlanIntensity('dev')).toBeTrue();
        expect(component.isTrainingPlanIntensity('bad')).toBeFalse();
        expect(component.isSessionSyncMode('after_session')).toBeTrue();
        expect(component.isSessionSyncMode('bad')).toBeFalse();
        expect(component.isSessionVisibility('private')).toBeTrue();
        expect(component.isSessionVisibility('bad')).toBeFalse();
    });

    it('saves settings without changing the startup integration', async () => {
        const component = createComponent();

        component.updateSetting('theme', 'light');
        await component.saveSettings();

        expect(startupService.setLaunchOnSystemStartup).not.toHaveBeenCalled();
        expect(userService.saveSettings).toHaveBeenCalledWith(
            component.settings,
        );
        expect(component.savedSettings).toEqual(component.settings);
        expect(component.savedSettings).not.toBe(component.settings);
        expect(component.hasUnsavedChanges).toBeFalse();
    });

    it('updates startup integration before saving a changed preference', async () => {
        const component = createComponent();

        component.updateSetting('launch_on_system_startup', true);
        await component.saveSettings();

        expect(startupService.setLaunchOnSystemStartup).toHaveBeenCalledWith(
            true,
        );
        expect(userService.saveSettings).toHaveBeenCalled();
    });

    it('does not save when startup integration rejects the change', async () => {
        const component = createComponent();

        component.updateSetting('launch_on_system_startup', true);
        startupService.setLaunchOnSystemStartup.and.rejectWith(
            'Startup denied',
        );
        await component.saveSettings();

        expect(userService.saveSettings).not.toHaveBeenCalled();
        expect(component.hasUnsavedChanges).toBeTrue();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Startup denied',
            'error',
        );

        startupService.setLaunchOnSystemStartup.and.rejectWith(
            new Error('unknown'),
        );
        await component.saveSettings();

        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Failed to update launch on system startup setting',
            'error',
        );
    });

    it('detects when settings match or differ from the saved snapshot', () => {
        const component = createComponent();

        component.checkForUnsavedChanges();
        expect(component.hasUnsavedChanges).toBeFalse();

        component.settings.font_size += 1;
        component.checkForUnsavedChanges();
        expect(component.hasUnsavedChanges).toBeTrue();

        component.settings.font_size = component.savedSettings.font_size;
        component.checkForUnsavedChanges();
        expect(component.hasUnsavedChanges).toBeFalse();
    });
});
