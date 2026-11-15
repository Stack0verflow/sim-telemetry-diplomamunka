import { Injectable, Signal, signal } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { openUrl, revealItemInDir } from '@tauri-apps/plugin-opener';
import {
    LocalAiHealthCheckResult,
    LocalAiRuntimeInfo,
    LocalModelInfo,
    ModelInstallEvent,
} from '../interfaces/LocalModel';

@Injectable({
    providedIn: 'root',
})
export class LocalModel {
    private readonly modelInfoState = signal<LocalModelInfo | null>(null);
    private readonly runtimeInfoState = signal<LocalAiRuntimeInfo | null>(null);
    private readonly runtimeTestInProgressState = signal(false);
    private installPromise: Promise<LocalModelInfo> | null = null;
    private runtimeTestPromise: Promise<LocalAiHealthCheckResult> | null = null;
    private runtimeListenerPromise: Promise<void> | null = null;
    private runtimeUnlisten: UnlistenFn | null = null;

    readonly modelInfo: Signal<LocalModelInfo | null> =
        this.modelInfoState.asReadonly();
    readonly runtimeInfo: Signal<LocalAiRuntimeInfo | null> =
        this.runtimeInfoState.asReadonly();
    readonly runtimeTestInProgress: Signal<boolean> =
        this.runtimeTestInProgressState.asReadonly();

    async refreshModelInfo(): Promise<LocalModelInfo> {
        const info = await invoke<LocalModelInfo>('get_local_model_info');
        this.modelInfoState.set(info);
        return info;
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

    async setInstallationBase(baseDirectory: string): Promise<LocalModelInfo> {
        const info = await invoke<LocalModelInfo>(
            'set_local_model_installation_base',
            { baseDirectory },
        );
        this.modelInfoState.set(info);
        return info;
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

    install(): Promise<LocalModelInfo> {
        if (this.installPromise) {
            return this.installPromise;
        }

        const onEvent = new Channel<ModelInstallEvent>();
        onEvent.onmessage = (event) => {
            this.modelInfoState.update((current) =>
                current
                    ? {
                          ...current,
                          status: event.status,
                          downloaded_bytes: event.downloaded_bytes,
                          expected_size_bytes: event.total_bytes,
                      }
                    : current,
            );
        };

        this.modelInfoState.update((current) =>
            current ? { ...current, status: 'downloading' } : current,
        );

        this.installPromise = invoke<LocalModelInfo>('install_local_model', {
            onEvent,
        })
            .then((info) => {
                this.modelInfoState.set(info);
                return info;
            })
            .finally(async () => {
                this.installPromise = null;
                await Promise.allSettled([
                    this.refreshModelInfo(),
                    this.refreshRuntimeInfo(),
                ]);
            });

        return this.installPromise;
    }

    async cancelInstallation(): Promise<LocalModelInfo> {
        const info = await invoke<LocalModelInfo>('cancel_local_model_install');
        this.modelInfoState.set(info);
        return info;
    }

    async uninstall(): Promise<LocalModelInfo> {
        const info = await invoke<LocalModelInfo>('uninstall_local_model');
        this.modelInfoState.set(info);
        await this.refreshRuntimeInfo().catch(() => undefined);
        return info;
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

    showInFolder(): Promise<void> {
        const info = this.modelInfoState();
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
