import { Component, OnInit, Signal, signal } from '@angular/core';
import { Card } from '../../shared/elements/card/card';
import { MatIconModule } from '@angular/material/icon';
import { MatSlideToggleModule } from '@angular/material/slide-toggle';
import { MatButtonModule } from '@angular/material/button';
import { MatSliderModule } from '@angular/material/slider';
import { MatFormFieldModule } from '@angular/material/form-field';
import { MatInputModule } from '@angular/material/input';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { MatDialog, MatDialogModule } from '@angular/material/dialog';
import { Selector } from '../../shared/elements/selector/selector';
import {
    AccentColor,
    ACCENT_COLORS,
    FONT_SIZE_MIN,
    FONT_SIZE_MAX,
    Language,
    LANGUAGES,
    Theme,
    THEMES,
    Unit,
    UNITS,
    UserSettings,
    SamplingRate,
    SAMPLING_RATES,
    CoachingStyle,
    COACHING_STYLES,
    FeedbackDetail,
    FEEDBACK_DETAILS,
    TrainingIntensity,
    SessionSyncMode,
    SESSION_SYNC_MODES,
    SessionSyncModeText,
    SESSION_SYNC_MODE_DISPLAY_TEXTS,
    SessionVisibility,
    SESSION_VISIBILITIES,
    SetupVisibility,
    SETUP_VISIBILITIES,
    SamplingRateText,
    SAMPLING_RATE_DISPLAY_TEXTS,
    User as UserModel,
} from '../../shared/interfaces/User';
import { Game as GameService } from '../../shared/services/game';
import { User as UserService } from '../../shared/services/user';
import { CapitalizePipe } from '../../shared/pipes/capitalize-pipe';
import { Game } from '../../shared/interfaces/Game';
import { Common } from '../../shared/services/common';
import { Startup } from '../../shared/services/startup';
import { Router, RouterLink } from '@angular/router';
import { environment } from '../../../environments/environment';
import { Auth } from '../../shared/services/auth';
import {
    FormControl,
    FormGroup,
    ReactiveFormsModule,
    Validators,
} from '@angular/forms';
import { HttpErrorResponse } from '@angular/common/http';
import { SessionSynchronization } from '../../shared/services/session-synchronization';
import { SetupSynchronization } from '../../shared/services/setup-synchronization';
import { LocalModel as LocalModelService } from '../../shared/services/local-model';
import {
    LocalAiHealthCheckResult,
    LocalAiRuntimeInfo,
    LocalModelCatalogInfo,
    LocalModelInfo,
    LocalModelTier,
    ModelManagerError,
} from '../../shared/interfaces/LocalModel';
import { ConfirmDialog } from '../../shared/elements/confirm-dialog/confirm-dialog';
import { firstValueFrom } from 'rxjs';
import {
    createApiFailureLog,
    normalizeApiError,
} from '../../shared/utilities/api-error';

@Component({
    selector: 'app-settings',
    imports: [
        Card,
        MatButtonModule,
        MatIconModule,
        MatFormFieldModule,
        MatInputModule,
        MatProgressBarModule,
        MatDialogModule,
        MatSlideToggleModule,
        MatSliderModule,
        Selector,
        CapitalizePipe,
        RouterLink,
        ReactiveFormsModule,
    ],
    templateUrl: './settings.html',
    styleUrl: './settings.scss',
})
export class Settings implements OnInit {
    developerToolsEnabled = environment.developerTools;
    readonly currentUser: Signal<UserModel | null>;
    readonly localModelCatalog: Signal<LocalModelCatalogInfo | null>;
    readonly localModelInfo: Signal<LocalModelInfo | null>;
    readonly localAiRuntimeInfo: Signal<LocalAiRuntimeInfo | null>;
    readonly localAiTestInProgress: Signal<boolean>;
    readonly localAiHealthCheckResult = signal<LocalAiHealthCheckResult | null>(
        null,
    );
    readonly localAiHealthCheckError = signal<string | null>(null);
    readonly localModelRemovalInProgress = signal(false);
    readonly localModelSelectionInProgress = signal<string | null>(null);
    readonly localModelLoadFailed = signal(false);
    games: Game[] = [];
    showManualGameForm: boolean = false;
    selectedManualGameId: string | null = null;
    manualGameLocation: string = '';
    guestUsername: string = '';

    unitOptions: Unit[] = [...UNITS];
    languageOptions: Language[] = [...LANGUAGES];
    themeOptions: Theme[] = [...THEMES];
    accentColorOptions: AccentColor[] = [...ACCENT_COLORS];
    fontSizeMin = FONT_SIZE_MIN;
    fontSizeMax = FONT_SIZE_MAX;
    samplingRateOptions: SamplingRate[] = [...SAMPLING_RATES];
    samplingRateOptionTexts: SamplingRateText[] = [
        ...SAMPLING_RATE_DISPLAY_TEXTS,
    ];
    coachingStyleOptions: CoachingStyle[] = [...COACHING_STYLES];
    feedbackDetailOptions: FeedbackDetail[] = [...FEEDBACK_DETAILS];
    trainingPlanIntensityOptions: TrainingIntensity[] = [];
    sessionSyncModeOptions: SessionSyncMode[] = [...SESSION_SYNC_MODES];
    sessionSyncModeOptionTexts: SessionSyncModeText[] = [
        ...SESSION_SYNC_MODE_DISPLAY_TEXTS,
    ];
    sessionVisibilityOptions: SessionVisibility[] = [...SESSION_VISIBILITIES];
    setupVisibilityOptions: SetupVisibility[] = [...SETUP_VISIBILITIES];

    // settings is the current state of the settings in the UI,
    // savedSettings is the state of the settings when they were last saved
    settings: UserSettings;
    savedSettings: UserSettings;

    hasUnsavedChanges = false;

    protected readonly passwordHidden = signal(true);
    protected readonly loginProcess = signal(false);
    protected readonly editingGuestUsername = signal(false);

    protected readonly loginForm = new FormGroup({
        username: new FormControl('', {
            nonNullable: true,
            validators: [Validators.required, Validators.minLength(5)],
        }),
        password: new FormControl('', {
            nonNullable: true,
            validators: [Validators.required, Validators.minLength(8)],
        }),
    });

    constructor(
        private commonService: Common,
        private authService: Auth,
        private gameService: GameService,
        private localModelService: LocalModelService,
        private sessionSynchronization: SessionSynchronization,
        private setupSynchronization: SetupSynchronization,
        private startupService: Startup,
        private userService: UserService,
        private router: Router,
        private dialog: MatDialog,
    ) {
        this.currentUser = this.authService.currentUser;
        this.localModelCatalog = this.localModelService.modelCatalog;
        this.localModelInfo = this.localModelService.selectedModel;
        this.localAiRuntimeInfo = this.localModelService.runtimeInfo;
        this.localAiTestInProgress =
            this.localModelService.runtimeTestInProgress;

        const settings = this.userService.getSettings();
        this.settings = { ...settings };
        this.savedSettings = { ...settings };
        this.guestUsername = this.userService.getGuestUsername();
        this.trainingPlanIntensityOptions =
            this.userService.getAllowedTrainingIntensities();
    }

    ngOnInit(): void {
        this.loadInitialData();
    }

    async loadInitialData(): Promise<void> {
        this.localModelLoadFailed.set(false);
        const [gamesResult, modelResult, runtimeResult] =
            await Promise.allSettled([
                this.gameService.getAllGames(),
                this.localModelService.refreshModels(),
                this.localModelService.refreshRuntimeInfo(),
            ]);

        if (gamesResult.status === 'fulfilled') {
            this.games = gamesResult.value;
        }

        if (modelResult.status === 'rejected') {
            this.handleLocalModelLoadFailure(modelResult.reason);
        } else if (runtimeResult.status === 'rejected') {
            this.showModelError(
                runtimeResult.reason,
                'Failed to load the local AI runtime status',
            );
        }
    }

    async retryLocalModelInfo(): Promise<void> {
        this.localModelLoadFailed.set(false);
        const [modelResult, runtimeResult] = await Promise.allSettled([
            this.localModelService.refreshModels(),
            this.localModelService.refreshRuntimeInfo(),
        ]);

        if (modelResult.status === 'rejected') {
            this.handleLocalModelLoadFailure(modelResult.reason);
        } else if (runtimeResult.status === 'rejected') {
            this.showModelError(
                runtimeResult.reason,
                'Failed to load the local AI runtime status',
            );
        }
    }

    displayModelInfo(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): string {
        if (!model) {
            return '';
        }

        return `${model.creator} with ${model.parameter_count} parameters (${model.quantization})`;
    }

    localModelInstallationBase(): string {
        return (
            this.localModelService.modelCatalog()?.install_base_directory ?? ''
        );
    }

    canChangeLocalModelInstallationLocation(): boolean {
        const catalog = this.localModelService.modelCatalog();
        return !!(
            catalog &&
            catalog.models.every((model) => model.status === 'not_installed') &&
            !this.localModelRemovalInProgress()
        );
    }

    async selectLocalModelInstallationFolder(): Promise<void> {
        if (
            !this.localModelCatalog() ||
            !this.canChangeLocalModelInstallationLocation()
        ) {
            return;
        }

        try {
            const location =
                await this.localModelService.selectInstallationBase(
                    this.localModelService.modelCatalog()
                        ?.install_base_directory,
                );
            if (location) {
                await this.persistLocalModelInstallationBase(location);
            }
        } catch (error) {
            this.showModelError(
                error,
                'Failed to select the local model installation folder',
            );
        }
    }

    async updateLocalModelInstallationBase(event: Event): Promise<void> {
        const input = event.target as HTMLInputElement;
        const catalog = this.localModelCatalog();
        if (!catalog || !this.canChangeLocalModelInstallationLocation()) {
            if (catalog) {
                input.value =
                    this.localModelService.modelCatalog()
                        ?.install_base_directory ?? '';
            }
            return;
        }

        const updated = await this.persistLocalModelInstallationBase(
            input.value,
        );
        if (!updated) {
            input.value =
                this.localModelService.modelCatalog()?.install_base_directory ??
                '';
        }
    }

    async persistLocalModelInstallationBase(
        location: string,
    ): Promise<boolean> {
        try {
            await this.localModelService.setInstallationBase(location);
            return true;
        } catch (error) {
            this.showModelError(
                error,
                'Failed to change the local model installation folder',
            );
            return false;
        }
    }

    async installLocalModel(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): Promise<void> {
        if (!model) {
            return;
        }
        this.localAiHealthCheckResult.set(null);
        this.localAiHealthCheckError.set(null);
        try {
            await this.localModelService.install(model.model_id);
            this.commonService.openSnackBar(
                `${model.display_name} installed`,
                'success',
            );
        } catch (error) {
            if (this.isModelManagerError(error) && error.code === 'cancelled') {
                return;
            }
            this.showModelError(error, 'Failed to install the local LLM model');
        }
    }

    async cancelLocalModelInstallation(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): Promise<void> {
        if (!model) {
            return;
        }
        try {
            await this.localModelService.cancelInstallation(model.model_id);
        } catch (error) {
            this.showModelError(
                error,
                'Failed to cancel the local LLM model download',
            );
        }
    }

    async selectLocalModel(
        model: LocalModelInfo,
        selectionInput?: HTMLInputElement,
    ): Promise<void> {
        if (this.isLocalModelSelectionDisabled(model)) {
            return;
        }

        this.localModelSelectionInProgress.set(model.model_id);
        this.localAiHealthCheckResult.set(null);
        this.localAiHealthCheckError.set(null);
        try {
            await this.localModelService.selectModel(model.model_id);
            this.commonService.openSnackBar(
                `${model.display_name} selected`,
                'success',
            );
        } catch (error) {
            this.restoreLocalModelSelection(selectionInput);
            this.showModelError(
                error,
                `Failed to select ${model.display_name}`,
            );
        } finally {
            this.localModelSelectionInProgress.set(null);
        }
    }

    /** Restores the native radio group after a model selection request is rejected. */
    private restoreLocalModelSelection(
        selectionInput?: HTMLInputElement,
    ): void {
        const selectedModelId = this.localModelCatalog()?.selected_model_id;
        const catalogue = selectionInput?.closest('.local-model-catalog');
        catalogue
            ?.querySelectorAll<HTMLInputElement>(
                'input[name="selected-local-model"]',
            )
            .forEach((radio) => {
                radio.checked = radio.dataset['modelId'] === selectedModelId;
            });
    }

    async confirmLocalModelRemoval(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): Promise<void> {
        if (
            !model ||
            this.isLocalModelBusy(model) ||
            this.localAiTestInProgress() ||
            this.localModelRemovalInProgress()
        ) {
            return;
        }

        const isInstalled = model.status === 'installed';
        const isSelected = this.isLocalModelSelected(model);
        const dialogRef = this.dialog.open(ConfirmDialog, {
            panelClass: 'confirm-dialog-panel',
        });
        dialogRef.componentRef?.setInput(
            'title',
            isInstalled
                ? `Uninstall ${model.display_name}`
                : 'Remove model files',
        );
        dialogRef.componentRef?.setInput(
            'description',
            isInstalled
                ? isSelected
                    ? 'This is the selected model. Uninstalling it will make local AI unavailable until you install and select another model. Existing telemetry analysis remains available.'
                    : 'This removes the local LLM model from this computer. Existing telemetry analysis remains available, and you can download the model again later.'
                : 'This removes the partial or invalid model files. A future installation will start from the beginning.',
        );
        dialogRef.componentRef?.setInput('cancelButtonTitle', 'Cancel');
        dialogRef.componentRef?.setInput(
            'confirmButtonTitle',
            isInstalled ? 'Uninstall' : 'Remove',
        );

        const confirmed = await firstValueFrom(dialogRef.afterClosed());
        if (!confirmed) {
            return;
        }

        try {
            this.localModelRemovalInProgress.set(true);
            this.localAiHealthCheckResult.set(null);
            this.localAiHealthCheckError.set(null);
            await this.localModelService.uninstall(model.model_id);
            this.commonService.openSnackBar(
                isInstalled
                    ? `${model.display_name} uninstalled`
                    : 'Local model files removed',
                'success',
            );
        } catch (error) {
            this.showModelError(error, 'Failed to remove the local LLM model');
        } finally {
            this.localModelRemovalInProgress.set(false);
        }
    }

    async showLocalModelInFolder(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): Promise<void> {
        if (!model) {
            return;
        }
        try {
            await this.localModelService.showInFolder(model.model_id);
        } catch (error) {
            this.showModelError(error, 'Failed to open the model folder');
        }
    }

    async openModelUrl(url: string): Promise<void> {
        try {
            await this.localModelService.openExternalUrl(url);
        } catch (error) {
            this.showModelError(error, 'Failed to open the model URL');
        }
    }

    async testLocalAiRuntime(): Promise<void> {
        if (this.isLocalAiTestDisabled()) {
            return;
        }

        this.localAiHealthCheckResult.set(null);
        this.localAiHealthCheckError.set(null);
        try {
            const result = await this.localModelService.testRuntime();
            this.localAiHealthCheckResult.set(result);
            this.commonService.openSnackBar(
                'Local LLM model test completed successfully',
                'success',
            );
        } catch (error) {
            this.localAiHealthCheckError.set(
                this.modelErrorMessage(error, 'Local LLM model test failed'),
            );
            this.showModelError(error, 'Local LLM model test failed');
        }
    }

    /** Checks if the local LLM model is currently having a download, verification, or cancellation in progress. */
    isLocalModelBusy(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): boolean {
        return ['downloading', 'verifying', 'cancelling'].includes(
            model?.status ?? '',
        );
    }

    /** Checks if any local model has an active operation in progress. */
    hasActiveLocalModelOperation(): boolean {
        return (
            this.localModelCatalog()?.models.some((model) =>
                this.isLocalModelBusy(model),
            ) ?? false
        );
    }

    isLocalModelSelected(model: LocalModelInfo): boolean {
        return this.localModelCatalog()?.selected_model_id === model.model_id;
    }

    isLocalModelSelectionDisabled(model: LocalModelInfo): boolean {
        const runtime = this.localAiRuntimeInfo();
        const runtimeBusy = Boolean(
            runtime?.activeRequestId ||
            runtime?.queuedRequestCount ||
            ['loading', 'generating', 'unloading'].includes(
                runtime?.status ?? '',
            ),
        );
        return (
            model.status !== 'installed' ||
            runtimeBusy ||
            this.hasActiveLocalModelOperation() ||
            this.localAiTestInProgress() ||
            this.localModelRemovalInProgress() ||
            this.localModelSelectionInProgress() !== null
        );
    }

    getLocalModelTierText(tier: LocalModelTier): string {
        switch (tier) {
            case 'lightweight':
                return 'Lightweight';
            case 'balanced':
                return 'Balanced';
            case 'large':
                return 'Higher quality';
        }
    }

    getLocalModelTierDescription(tier: LocalModelTier): string {
        switch (tier) {
            case 'lightweight':
                return 'Lowest resource use and fastest responses, but lower quality.';
            case 'balanced':
                return 'Recommended balance of response quality and speed.';
            case 'large':
                return 'Larger model with higher resource requirements, but potentially higher quality.';
        }
    }

    /**
     * Checks if the local AI runtime test is currently disabled.
     *
     * Returns `true` if the local AI runtime is unavailable, the local model is busy or
     * being removed, a local AI test is already in progress, or the runtime status indicates
     * that the model is loading, generating, or unloading.
     */
    isLocalAiTestDisabled(): boolean {
        const runtimeStatus = this.localAiRuntimeInfo()?.status;
        return (
            !runtimeStatus ||
            runtimeStatus === 'unavailable' ||
            this.isLocalModelBusy() ||
            this.localModelRemovalInProgress() ||
            this.localAiTestInProgress() ||
            ['loading', 'generating', 'unloading'].includes(runtimeStatus ?? '')
        );
    }

    /** Returns the status text of the local AI runtime based on its current state. */
    getLocalAiRuntimeStatusText(): string {
        switch (this.localAiRuntimeInfo()?.status) {
            case 'unavailable':
                return 'Unavailable';
            case 'unloaded':
                return 'Ready to load';
            case 'loading':
                return 'Loading model';
            case 'ready':
                return 'Ready';
            case 'generating':
                return 'Generating';
            case 'unloading':
                return 'Unloading model';
            case 'error':
                return 'Error';
            default:
                return 'Loading';
        }
    }

    /** Returns the compute backend and device selected for the current runtime. */
    getLocalAiComputeText(): string {
        const runtime = this.localAiRuntimeInfo();
        if (!runtime?.computeBackend) {
            return 'Not detected yet';
        }

        const backendNames = {
            cpu: 'CPU',
            vulkan: 'Vulkan',
            metal: 'Metal',
        } as const;
        const backend = backendNames[runtime.computeBackend];
        return runtime.computeDevice
            ? `${backend} · ${runtime.computeDevice}`
            : backend;
    }

    /** Whether the saved acceleration preference differs from the running process. */
    isHardwareAccelerationRestartRequired(): boolean {
        const runtime = this.localAiRuntimeInfo();
        return (
            runtime !== null &&
            this.savedSettings.enable_hardware_acceleration !==
                runtime.hardwareAccelerationEnabled
        );
    }

    /** Formats a duration in milliseconds into a human-readable string in seconds. */
    formatDuration(milliseconds: number): string {
        return `${(milliseconds / 1000).toFixed(2)}s`;
    }

    /** Returns the download progress of the local LLM model as a percentage. */
    getLocalModelProgress(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): number {
        if (!model || model.expected_size_bytes <= 0) {
            return 0;
        }

        return Math.min(
            100,
            (model.downloaded_bytes / model.expected_size_bytes) * 100,
        );
    }

    /** Returns the status text of the local LLM model based on its current state. */
    getLocalModelStatusText(
        model: LocalModelInfo | null = this.localModelInfo(),
    ): string {
        switch (model?.status) {
            case 'partial':
                return 'Download paused';
            case 'downloading':
                return 'Downloading';
            case 'verifying':
                return 'Verifying download';
            case 'cancelling':
                return 'Cancelling';
            case 'installed':
                return 'Installed';
            case 'corrupt':
                return 'Repair required';
            case 'not_installed':
                return 'Not installed';
            default:
                return 'Loading';
        }
    }

    /**
     * Formats a byte value into a human-readable string with appropriate units.
     *
     * @example
     * formatBytes(1024) // "1.0 KB"
     * formatBytes(1348576) // "1.3 MB"
     * formatBytes(2707513696) // "2.71 GB"
     */
    formatBytes(bytes: number | null): string {
        if (bytes === null || !Number.isFinite(bytes) || bytes < 0) {
            return 'Unknown';
        }

        const units = ['B', 'KB', 'MB', 'GB', 'TB'];
        let value = bytes;
        let unitIndex = 0;
        while (value >= 1000 && unitIndex < units.length - 1) {
            value /= 1000;
            unitIndex++;
        }

        const fractionDigits = unitIndex >= 3 ? 2 : unitIndex === 0 ? 0 : 1;
        return `${value.toFixed(fractionDigits)} ${units[unitIndex]}`;
    }

    /**
     * Formats a date string into a human-readable local date and time string.
     */
    formatModelDate(value: string): string {
        const date = new Date(value);
        return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
    }

    private isModelManagerError(error: unknown): error is ModelManagerError {
        return Boolean(
            error &&
            typeof error === 'object' &&
            'code' in error &&
            'message' in error,
        );
    }

    private showModelError(error: unknown, fallback: string): void {
        this.commonService.openSnackBar(
            this.modelErrorMessage(error, fallback),
            'error',
        );
    }

    /** Returns an appropriate error message based on the provided error or fallback string. */
    private modelErrorMessage(error: unknown, fallback: string): string {
        return this.localModelService.getErrorMessage(error, fallback);
    }

    private handleLocalModelLoadFailure(error: unknown): void {
        this.localModelLoadFailed.set(true);
        this.showModelError(
            error,
            'Failed to load local LLM model information',
        );
    }

    getInstalledGames(): Game[] {
        return this.games.filter((g) => g.location);
    }

    getNotInstalledGames(): Game[] {
        return this.games.filter((g) => !g.location);
    }

    getNotInstalledGameNames(): string[] {
        return this.getNotInstalledGames().map((g) => g.name);
    }

    openManualGameForm(): void {
        this.showManualGameForm = true;
    }

    closeManualGameForm(): void {
        this.showManualGameForm = false;
        this.selectedManualGameId = null;
        this.manualGameLocation = '';
    }

    selectManualGame(gameId: string): void {
        const isGameExists = this.getNotInstalledGames().some(
            (game) => game.id === gameId,
        );

        if (isGameExists) {
            this.selectedManualGameId = gameId;
        }
    }

    getSelectedManualGameName(): string | null {
        return (
            this.getNotInstalledGames().find(
                (game) => game.id === this.selectedManualGameId,
            )?.name ?? null
        );
    }

    canAddManualGame(): boolean {
        return Boolean(
            this.selectedManualGameId && this.manualGameLocation.trim(),
        );
    }

    updateManualGameLocation(event: Event): void {
        this.manualGameLocation = (event.target as HTMLInputElement).value;
    }

    updateGuestUsername(event: Event): void {
        this.guestUsername = (event.target as HTMLInputElement).value;
        this.userService.saveGuestUsername(this.guestUsername);
    }

    async selectInstalledGameFolder(game: Game): Promise<void> {
        try {
            const location = await this.gameService.selectGameFolder(
                game.location,
            );

            if (location) {
                await this.persistGameLocation(game.id, location);
            }
        } catch (error) {
            this.showGameLocationError(error);
        }
    }

    async updateInstalledGameLocation(game: Game, event: Event): Promise<void> {
        const input = event.target as HTMLInputElement;
        const updated = await this.persistGameLocation(game.id, input.value);

        if (!updated) {
            input.value = game.location ?? '';
        }
    }

    async selectManualGameFolder(): Promise<void> {
        try {
            const location = await this.gameService.selectGameFolder(
                this.manualGameLocation || undefined,
            );

            if (location) {
                this.manualGameLocation = location;
            }
        } catch (error) {
            this.showGameLocationError(error);
        }
    }

    async addManualGame(): Promise<void> {
        if (!this.selectedManualGameId || !this.manualGameLocation.trim()) {
            return;
        }

        const updated = await this.persistGameLocation(
            this.selectedManualGameId,
            this.manualGameLocation,
        );

        if (updated) {
            this.closeManualGameForm();
        }
    }

    // persists the game location to the backend and updates the local games array
    async persistGameLocation(
        gameId: string,
        location: string,
    ): Promise<boolean> {
        try {
            const updatedGame = await this.gameService.updateGameLocation(
                gameId,
                location,
            );

            this.games = this.games.map((game) =>
                game.id === updatedGame.id ? updatedGame : game,
            );

            return true;
        } catch (error) {
            this.showGameLocationError(error);

            return false;
        }
    }

    showGameLocationError(error: unknown): void {
        const message =
            typeof error === 'string'
                ? error
                : 'The selected game folder is not valid';

        this.commonService.openSnackBar(message, 'error');
    }

    getSamplingRateOptionTexts(): string[] {
        return this.samplingRateOptionTexts;
    }

    getDefaultSamplingRateText(): string {
        const samplingRateIndex: number = this.samplingRateOptions.findIndex(
            (o) => o === this.settings.default_sampling_rate,
        );
        return this.samplingRateOptionTexts.at(samplingRateIndex) ?? '';
    }

    // updates a setting in the settings object by key and value
    updateSetting<K extends keyof UserSettings>(
        setting: K,
        value: UserSettings[K],
    ): void {
        this.settings[setting] = value;
        this.checkForUnsavedChanges();
    }

    updateUnit(value: string): void {
        if (this.isUnit(value)) {
            this.updateSetting('unit', value);
        }
    }

    updateLanguage(value: string): void {
        if (this.isLanguage(value)) {
            this.updateSetting('language', value);
        }
    }

    updateSamplingRate(value: string): void {
        const samplingRateIndex: number =
            this.samplingRateOptionTexts.findIndex((o) => o === value);
        const selectedSamplingRate =
            this.samplingRateOptions.at(samplingRateIndex) ?? '';
        if (this.isSamplingRate(selectedSamplingRate)) {
            this.updateSetting('default_sampling_rate', selectedSamplingRate);
        }
    }

    updateCoachingStyle(value: string): void {
        if (this.isCoachingStyle(value)) {
            this.updateSetting('coaching_style', value);
        }
    }

    updateFeedbackDetail(value: string): void {
        if (this.isFeedbackDetail(value)) {
            this.updateSetting('feedback_detail_level', value);
        }
    }

    updateTrainingPlanIntensity(value: string): void {
        if (this.isTrainingPlanIntensity(value)) {
            this.updateSetting('training_plan_intensity', value);
        }
    }

    getSessionSyncModeText(): string {
        const modeIndex = this.sessionSyncModeOptions.findIndex(
            (mode) => mode === this.settings.session_sync_mode,
        );

        if (modeIndex === -1) {
            return '';
        }

        return this.sessionSyncModeOptionTexts.at(modeIndex) ?? '';
    }

    updateSessionSyncMode(value: string): void {
        const modeIndex = this.sessionSyncModeOptionTexts.findIndex(
            (text) => text === value,
        );

        if (modeIndex === -1) {
            return;
        }

        const selectedMode = this.sessionSyncModeOptions.at(modeIndex) ?? '';

        if (this.isSessionSyncMode(selectedMode)) {
            this.updateSetting('session_sync_mode', selectedMode);
        }
    }

    updateSessionVisibility(value: string): void {
        if (this.isSessionVisibility(value)) {
            this.updateSetting('synced_session_visibility', value);
        }
    }

    updateSetupVisibility(value: string): void {
        if (this.isSetupVisibility(value)) {
            this.updateSetting('synced_setup_visibility', value);
        }
    }

    // saves the current settings
    async saveSettings(): Promise<void> {
        // check if the launch on system startup setting has changed
        const launchOnStartupChanged =
            this.settings.launch_on_system_startup !==
            this.savedSettings.launch_on_system_startup;

        // if it has changed, update the operating system setting for launching on startup
        if (launchOnStartupChanged) {
            try {
                await this.startupService.setLaunchOnSystemStartup(
                    this.settings.launch_on_system_startup,
                );
            } catch (error) {
                const message =
                    typeof error === 'string'
                        ? error
                        : 'Failed to update launch on system startup setting';

                this.commonService.openSnackBar(message, 'error');
                return;
            }
        }

        // if there were no errors, save the settings
        this.userService.saveSettings(this.settings);
        this.savedSettings = { ...this.settings };
        this.hasUnsavedChanges = false;
    }

    // checks if there are any unsaved changes by comparing the current settings with the saved settings
    checkForUnsavedChanges(): void {
        const settingNames = Object.keys(this.settings) as Array<
            keyof UserSettings
        >;

        // if any setting has a different value than the saved settings, then there are unsaved changes
        this.hasUnsavedChanges = settingNames.some(
            (setting) => this.settings[setting] !== this.savedSettings[setting],
        );
    }

    // checks if the given value is a valid unit
    isUnit(value: string): value is Unit {
        return this.unitOptions.includes(value as Unit);
    }

    // checks if the given value is a valid language
    isLanguage(value: string): value is Language {
        return this.languageOptions.includes(value as Language);
    }

    // checks if the given value is a sampling rate
    isSamplingRate(value: string): value is SamplingRate {
        return this.samplingRateOptions.includes(value as SamplingRate);
    }

    // checks if the given value is a coaching style
    isCoachingStyle(value: string): value is CoachingStyle {
        return this.coachingStyleOptions.includes(value as CoachingStyle);
    }

    // checks if the given value is a feedback detail
    isFeedbackDetail(value: string): value is FeedbackDetail {
        return this.feedbackDetailOptions.includes(value as FeedbackDetail);
    }

    // checks if the given value is a training plan intensity
    isTrainingPlanIntensity(value: string): value is TrainingIntensity {
        return this.trainingPlanIntensityOptions.includes(
            value as TrainingIntensity,
        );
    }

    // checks if the given value is a session synchronization mode
    isSessionSyncMode(value: string): value is SessionSyncMode {
        return this.sessionSyncModeOptions.includes(value as SessionSyncMode);
    }

    // checks if the given value is a session visibility
    isSessionVisibility(value: string): value is SessionVisibility {
        return this.sessionVisibilityOptions.includes(
            value as SessionVisibility,
        );
    }

    // checks if the given value is a setup visibility
    isSetupVisibility(value: string): value is SetupVisibility {
        return this.setupVisibilityOptions.includes(value as SetupVisibility);
    }

    startLoginProcess(): void {
        this.loginProcess.update(() => true);
    }

    editGuestUsername(): void {
        this.editingGuestUsername.update(() => true);
    }

    login(): void {
        if (this.loginForm.valid) {
            this.authService.login(this.loginForm.getRawValue()).subscribe({
                next: (user) => {
                    if (user) {
                        void this.completeLogin();
                    }
                },
                error: (httpError: HttpErrorResponse) => {
                    const failure = normalizeApiError(
                        httpError,
                        'Login failed',
                    );
                    console.error(
                        'Login failed:',
                        createApiFailureLog(
                            'authentication_failed',
                            'login',
                            failure,
                        ),
                    );
                    this.commonService.openSnackBar(
                        failure.userMessage,
                        'error',
                    );
                },
            });
        }
    }

    /**
     * Completes the login process by synchronizing setups if auto-sync is enabled,
     * shows appropriate messages based on the success of the synchronization,
     * and navigates to the dashboard after the process finished.
     */
    private async completeLogin(): Promise<void> {
        let synchronizationSucceeded = true;

        // synchronize setups if auto-sync is enabled
        if (this.savedSettings.auto_sync_setups) {
            try {
                await this.setupSynchronization.synchronizeAll(
                    this.savedSettings.synced_setup_visibility,
                );
            } catch (error) {
                synchronizationSucceeded = false;
                const failure = normalizeApiError(
                    error,
                    'Setup synchronization failed',
                );
                console.error(
                    'Failed to synchronize setups after login:',
                    createApiFailureLog(
                        'setup_synchronization_failed',
                        'post-login',
                        failure,
                    ),
                );
                this.commonService.openSnackBar(
                    failure.kind === 'unauthenticated'
                        ? failure.userMessage
                        : `Login succeeded, but setup synchronization failed: ${failure.userMessage}`,
                    'error',
                );

                // stay on the settings page if the user is unauthenticated
                if (failure.kind === 'unauthenticated') {
                    return;
                }
            }
        }

        // session synchronization still runs after a non-authentication setup
        // failure because the API accepts unknown setup IDs as null links
        if (
            this.savedSettings.auto_sync_sessions &&
            this.authService.currentUser()
        ) {
            try {
                await this.sessionSynchronization.synchronizeAll(
                    this.savedSettings.synced_session_visibility,
                );
            } catch (error) {
                synchronizationSucceeded = false;
                const failure = normalizeApiError(
                    error,
                    'Session synchronization failed',
                );
                console.error(
                    'Failed to synchronize sessions after login:',
                    createApiFailureLog(
                        'session_synchronization_failed',
                        'post-login',
                        failure,
                    ),
                );
                this.commonService.openSnackBar(
                    failure.kind === 'unauthenticated'
                        ? failure.userMessage
                        : `Login succeeded, but session synchronization failed: ${failure.userMessage}`,
                    'error',
                );

                // stay on the settings page if the user is unauthenticated
                if (failure.kind === 'unauthenticated') {
                    return;
                }
            }
        }

        // only show login successful message if synchronization succeeded
        if (synchronizationSucceeded) {
            this.commonService.openSnackBar('Login successful', 'success');
        }

        // navigate to the dashboard anyway after the login process finished
        void this.router.navigate(['/dashboard']);
    }

    logout(): void {
        this.authService.logout().subscribe({
            error: (httpError: HttpErrorResponse) => {
                const failure = normalizeApiError(httpError, 'Logout failed');
                console.error(
                    'Logout failed:',
                    createApiFailureLog(
                        'authentication_failed',
                        'logout',
                        failure,
                    ),
                );
                this.commonService.openSnackBar(failure.userMessage, 'error');
            },
        });
    }
}
