import { Injectable, Signal, signal } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';
import { openUrl, revealItemInDir } from '@tauri-apps/plugin-opener';
import { LocalModelInfo, ModelInstallEvent } from '../interfaces/LocalModel';

@Injectable({
    providedIn: 'root',
})
export class LocalModel {
    private readonly modelInfoState = signal<LocalModelInfo | null>(null);
    private installPromise: Promise<LocalModelInfo> | null = null;

    readonly modelInfo: Signal<LocalModelInfo | null> =
        this.modelInfoState.asReadonly();

    async refreshModelInfo(): Promise<LocalModelInfo> {
        const info = await invoke<LocalModelInfo>('get_local_model_info');
        this.modelInfoState.set(info);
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
                await this.refreshModelInfo().catch(() => undefined);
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
}
