import { computed, Injectable, Signal, signal } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { openUrl, revealItemInDir } from '@tauri-apps/plugin-opener';
import {
    LocalAiHealthCheckResult,
    LocalAiRuntimeInfo,
    LocalModelCatalogInfo,
    LocalModelInfo,
    ModelInstallEvent,
    ModelManagerError,
} from '../interfaces/LocalModel';

@Injectable({
    providedIn: 'root',
})
export class LocalModel {
    private readonly modelCatalogState = signal<LocalModelCatalogInfo | null>(
        null,
    );
    private readonly runtimeInfoState = signal<LocalAiRuntimeInfo | null>(null);
    private readonly runtimeTestInProgressState = signal(false);
    private installPromise: Promise<LocalModelInfo> | null = null;
    private installingModelId: string | null = null;
    private runtimeTestPromise: Promise<LocalAiHealthCheckResult> | null = null;
    private runtimeListenerPromise: Promise<void> | null = null;
    private runtimeUnlisten: UnlistenFn | null = null;

    readonly modelCatalog: Signal<LocalModelCatalogInfo | null> =
        this.modelCatalogState.asReadonly();
    readonly selectedModel: Signal<LocalModelInfo | null> = computed(() => {
        const catalog = this.modelCatalogState();
        return (
            catalog?.models.find(
                (model) => model.model_id === catalog.selected_model_id,
            ) ?? null
        );
    });
    readonly runtimeInfo: Signal<LocalAiRuntimeInfo | null> =
        this.runtimeInfoState.asReadonly();
    readonly runtimeTestInProgress: Signal<boolean> =
        this.runtimeTestInProgressState.asReadonly();

    async refreshModels(): Promise<LocalModelCatalogInfo> {
        const catalog = await invoke<LocalModelCatalogInfo>('get_local_models');
        this.modelCatalogState.set(catalog);
        return catalog;
    }

    async refreshRuntimeInfo(): Promise<LocalAiRuntimeInfo> {
        await this.ensureRuntimeListener();
        const info = await invoke<LocalAiRuntimeInfo>(
            'get_local_ai_runtime_info',
        );
        this.runtimeInfoState.set(info);
        return info;
    }

    selectInstallationBase(defaultPath?: string): Promise<string | null> {
        return invoke('select_folder', {
            defaultPath,
            title: 'Select local LLM installation folder',
        });
    }

    async setInstallationBase(
        baseDirectory: string,
    ): Promise<LocalModelCatalogInfo> {
        const catalog = await invoke<LocalModelCatalogInfo>(
            'set_local_model_installation_base',
            { baseDirectory },
        );
        this.modelCatalogState.set(catalog);
        return catalog;
    }

    async selectModel(modelId: string): Promise<LocalModelCatalogInfo> {
        const selectedCatalog = await invoke<LocalModelCatalogInfo>(
            'select_local_model',
            { modelId },
        );
        this.modelCatalogState.set(selectedCatalog);

        const [catalogRefresh] = await Promise.allSettled([
            this.refreshModels(),
            this.refreshRuntimeInfo(),
        ]);
        return catalogRefresh.status === 'fulfilled'
            ? catalogRefresh.value
            : selectedCatalog;
    }

    async configureRuntime(
        hardwareAccelerationEnabled: boolean,
    ): Promise<LocalAiRuntimeInfo> {
        await this.ensureRuntimeListener();
        const info = await invoke<LocalAiRuntimeInfo>(
            'configure_local_ai_runtime',
            { hardwareAccelerationEnabled },
        );
        this.runtimeInfoState.set(info);
        return info;
    }

    install(modelId: string): Promise<LocalModelInfo> {
        if (this.installPromise) {
            if (this.installingModelId === modelId) {
                return this.installPromise;
            }
            return Promise.reject({
                code: 'operation_in_progress',
                message: `Another local model installation is already in progress (${this.installingModelId}).`,
            } satisfies ModelManagerError);
        }

        const onEvent = new Channel<ModelInstallEvent>();
        onEvent.onmessage = (event) => {
            this.modelCatalogState.update((current) => {
                if (!current) {
                    return current;
                }
                return {
                    ...current,
                    models: current.models.map((model) =>
                        model.model_id === event.model_id
                            ? {
                                  ...model,
                                  status: event.status,
                                  downloaded_bytes: event.downloaded_bytes,
                                  expected_size_bytes: event.total_bytes,
                              }
                            : model,
                    ),
                };
            });
        };

        this.modelCatalogState.update((current) =>
            current
                ? {
                      ...current,
                      models: current.models.map((model) =>
                          model.model_id === modelId
                              ? { ...model, status: 'downloading' }
                              : model,
                      ),
                  }
                : current,
        );

        this.installingModelId = modelId;
        this.installPromise = invoke<LocalModelCatalogInfo>(
            'install_local_model',
            {
                modelId,
                onEvent,
            },
        )
            .then((catalog) => {
                this.modelCatalogState.set(catalog);
                return this.requireModel(catalog, modelId);
            })
            .finally(async () => {
                await Promise.allSettled([
                    this.refreshModels(),
                    this.refreshRuntimeInfo(),
                ]);
                this.installPromise = null;
                this.installingModelId = null;
            });

        return this.installPromise;
    }

    async cancelInstallation(modelId: string): Promise<LocalModelInfo> {
        const catalog = await invoke<LocalModelCatalogInfo>(
            'cancel_local_model_install',
            { modelId },
        );
        this.modelCatalogState.set(catalog);
        return this.requireModel(catalog, modelId);
    }

    async uninstall(modelId: string): Promise<LocalModelInfo> {
        const catalog = await invoke<LocalModelCatalogInfo>(
            'uninstall_local_model',
            { modelId },
        );
        this.modelCatalogState.set(catalog);
        await this.refreshRuntimeInfo().catch(() => undefined);
        return this.requireModel(catalog, modelId);
    }

    testRuntime(): Promise<LocalAiHealthCheckResult> {
        if (this.runtimeTestPromise) {
            return this.runtimeTestPromise;
        }

        this.runtimeTestInProgressState.set(true);
        this.runtimeTestPromise = this.ensureRuntimeListener()
            .then(() =>
                invoke<LocalAiHealthCheckResult>('test_local_ai_runtime'),
            )
            .then((result) => {
                this.runtimeInfoState.set(result.runtimeInfo);
                return result;
            })
            .finally(async () => {
                await this.refreshRuntimeInfo().catch(() => undefined);
                this.runtimeTestPromise = null;
                this.runtimeTestInProgressState.set(false);
            });

        return this.runtimeTestPromise;
    }

    async cancelAiRequest(requestId: string): Promise<LocalAiRuntimeInfo> {
        const info = await invoke<LocalAiRuntimeInfo>(
            'cancel_local_ai_request',
            { requestId },
        );
        this.runtimeInfoState.set(info);
        return info;
    }

    showInFolder(modelId: string): Promise<void> {
        const info = this.modelCatalogState()?.models.find(
            (model) => model.model_id === modelId,
        );
        if (!info) {
            return Promise.resolve();
        }

        return revealItemInDir(info.install_directory);
    }

    openExternalUrl(url: string): Promise<void> {
        return openUrl(url);
    }

    /** Returns a stable user-facing message for known model-management errors. */
    getErrorMessage(error: unknown, fallback: string): string {
        if (!this.isModelManagerError(error)) {
            return typeof error === 'string' ? error : fallback;
        }

        const message = error.message.trim();
        switch (error.code) {
            case 'runtime_busy':
                return (
                    message ||
                    'Wait for the active AI request to finish before changing models.'
                );
            case 'model_not_installed':
                return (
                    message ||
                    'Install the model before selecting or testing it.'
                );
            case 'insufficient_space':
                return (
                    message ||
                    'There is not enough free disk space to install this model.'
                );
            default:
                return message || fallback;
        }
    }

    /** Finds a model in a catalogue response or reports an inconsistent backend response. */
    private requireModel(
        catalog: LocalModelCatalogInfo,
        modelId: string,
    ): LocalModelInfo {
        const model = catalog.models.find((item) => item.model_id === modelId);
        if (model) {
            return model;
        }
        throw {
            code: 'catalogue_inconsistent',
            message: `The local model catalogue did not include '${modelId}'.`,
        } satisfies ModelManagerError;
    }

    private isModelManagerError(error: unknown): error is ModelManagerError {
        return Boolean(
            error &&
            typeof error === 'object' &&
            'code' in error &&
            'message' in error &&
            typeof error.code === 'string' &&
            typeof error.message === 'string',
        );
    }

    /** Ensures that the runtime listener is set up and returns a promise that resolves when ready. */
    private ensureRuntimeListener(): Promise<void> {
        if (this.runtimeUnlisten) {
            return Promise.resolve();
        }

        if (this.runtimeListenerPromise) {
            return this.runtimeListenerPromise;
        }

        this.runtimeListenerPromise = listen<LocalAiRuntimeInfo>(
            'local_ai_runtime_status_changed',
            (event) => this.runtimeInfoState.set(event.payload),
        )
            .then((unlisten) => {
                this.runtimeUnlisten = unlisten;
            })
            .catch((error) => {
                this.runtimeListenerPromise = null;
                throw error;
            });

        return this.runtimeListenerPromise;
    }
}
