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
    private readonly installPromises = new Map<
        string,
        Promise<LocalModelCatalogInfo>
    >();
    private runtimeTestPromise: Promise<LocalAiHealthCheckResult> | null = null;
    private runtimeListenerPromise: Promise<void> | null = null;
    private runtimeUnlisten: UnlistenFn | null = null;

    readonly modelCatalog: Signal<LocalModelCatalogInfo | null> =
        this.modelCatalogState.asReadonly();
    readonly modelInfo: Signal<LocalModelInfo | null> = computed(() => {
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

    async refreshModelInfo(): Promise<LocalModelInfo> {
        const catalog = await this.refreshModels();
        const selected = catalog.models.find(
            (model) => model.model_id === catalog.selected_model_id,
        );
        if (!selected) {
            throw new Error(
                'The selected local model is missing from the catalogue',
            );
        }
        return selected;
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
        const catalog = await invoke<LocalModelCatalogInfo>(
            'select_local_model',
            { modelId },
        );
        this.modelCatalogState.set(catalog);
        await this.refreshRuntimeInfo().catch(() => undefined);
        return catalog;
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

    install(modelId: string): Promise<LocalModelCatalogInfo> {
        const existing = this.installPromises.get(modelId);
        if (existing) {
            return existing;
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

        const installPromise = invoke<LocalModelCatalogInfo>(
            'install_local_model',
            {
                modelId,
                onEvent,
            },
        )
            .then((catalog) => {
                this.modelCatalogState.set(catalog);
                return catalog;
            })
            .finally(async () => {
                this.installPromises.delete(modelId);
                await Promise.allSettled([
                    this.refreshModels(),
                    this.refreshRuntimeInfo(),
                ]);
            });
        this.installPromises.set(modelId, installPromise);

        return installPromise;
    }

    async cancelInstallation(modelId: string): Promise<LocalModelCatalogInfo> {
        const catalog = await invoke<LocalModelCatalogInfo>(
            'cancel_local_model_install',
            { modelId },
        );
        this.modelCatalogState.set(catalog);
        return catalog;
    }

    async uninstall(modelId: string): Promise<LocalModelCatalogInfo> {
        const catalog = await invoke<LocalModelCatalogInfo>(
            'uninstall_local_model',
            { modelId },
        );
        this.modelCatalogState.set(catalog);
        await this.refreshRuntimeInfo().catch(() => undefined);
        return catalog;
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
