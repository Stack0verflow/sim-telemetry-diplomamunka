import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import {
    LocalAiHealthCheckResult,
    LocalAiRuntimeInfo,
    LocalModelInfo,
} from '../interfaces/LocalModel';
import { LocalModel } from './local-model';

describe('LocalModel', () => {
    let service: LocalModel;
    let calls: Array<{ command: string; payload?: Record<string, unknown> }>;

    const modelInfo: LocalModelInfo = {
        model_id: 'qwen3.5-4b-q4-k-m',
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
        expected_size_bytes: 100,
        installed_size_bytes: null,
        downloaded_bytes: 0,
        available_space_bytes: 1000,
        install_directory: 'C:\\models',
        model_path: 'C:\\models\\model.gguf',
        installed_at: null,
        status: 'not_installed',
    };
    const runtimeInfo: LocalAiRuntimeInfo = {
        status: 'unloaded',
        modelId: modelInfo.model_id,
        activeRequestId: null,
        queuedRequestCount: 0,
        loadedAt: null,
        lastUsedAt: null,
        hardwareAccelerationEnabled: true,
        computeBackend: null,
        computeDevice: null,
        error: null,
    };
    const healthCheck: LocalAiHealthCheckResult = {
        runtimeInfo: { ...runtimeInfo, status: 'ready' },
        totalDurationMs: 1250,
        loadDurationMs: 1000,
        generationDurationMs: 250,
        promptTokens: 12,
        completionTokens: 1,
    };

    beforeEach(() => {
        calls = [];
        mockIPC(
            (command, payload) => {
                calls.push({
                    command,
                    payload: payload as Record<string, unknown> | undefined,
                });

                if (command === 'install_local_model') {
                    return {
                        ...modelInfo,
                        status: 'installed',
                        installed_size_bytes: modelInfo.expected_size_bytes,
                    };
                }

                if (command === 'cancel_local_model_install') {
                    return { ...modelInfo, status: 'cancelling' };
                }

                if (command === 'get_local_ai_runtime_info') {
                    return runtimeInfo;
                }

                if (command === 'configure_local_ai_runtime') {
                    return runtimeInfo;
                }

                if (command === 'test_local_ai_runtime') {
                    return healthCheck;
                }

                if (command === 'cancel_local_ai_request') {
                    return runtimeInfo;
                }

                return modelInfo;
            },
            { shouldMockEvents: true },
        );
        TestBed.configureTestingModule({});
        service = TestBed.inject(LocalModel);
    });

    afterEach(() => clearMocks());

    it('loads and stores model information', async () => {
        expect(service.modelInfo()).toBeNull();

        const info = await service.refreshModelInfo();

        expect(info).toEqual(modelInfo);
        expect(service.modelInfo()).toEqual(modelInfo);
        expect(calls[0]).toEqual({
            command: 'get_local_model_info',
            payload: {},
        });
    });

    it('forwards install, cancel and uninstall commands', async () => {
        await service.refreshModelInfo();
        const installed = await service.install();
        const cancelling = await service.cancelInstallation();
        const uninstalled = await service.uninstall();

        expect(installed.status).toBe('installed');
        expect(cancelling.status).toBe('cancelling');
        expect(uninstalled.status).toBe('not_installed');
        expect(calls.map((call) => call.command)).toEqual([
            'get_local_model_info',
            'install_local_model',
            'get_local_model_info',
            'get_local_ai_runtime_info',
            'cancel_local_model_install',
            'uninstall_local_model',
            'get_local_ai_runtime_info',
        ]);
        expect(calls[1].payload?.['onEvent']).toBeDefined();
    });

    it('keeps installation and runtime state independent and handles runtime events', async () => {
        await service.refreshModelInfo();
        await service.refreshRuntimeInfo();

        await emit('local_ai_runtime_status_changed', {
            ...runtimeInfo,
            status: 'generating',
            activeRequestId: 'request-1',
        });
        await Promise.resolve();

        expect(service.modelInfo()).toEqual(modelInfo);
        expect(service.runtimeInfo()?.status).toBe('generating');
        expect(service.runtimeInfo()?.activeRequestId).toBe('request-1');
    });

    it('configures hardware acceleration and stores the returned runtime state', async () => {
        await expectAsync(service.configureRuntime(false)).toBeResolvedTo(
            runtimeInfo,
        );

        expect(service.runtimeInfo()).toEqual(runtimeInfo);
        expect(calls[0]).toEqual({
            command: 'configure_local_ai_runtime',
            payload: { hardwareAccelerationEnabled: false },
        });
    });

    it('deduplicates concurrent health checks and can cancel a request', async () => {
        const first = service.testRuntime();
        const second = service.testRuntime();

        expect(first).toBe(second);
        await expectAsync(first).toBeResolvedTo(healthCheck);
        await service.cancelAiRequest('request-1');

        expect(
            calls.filter((call) => call.command === 'test_local_ai_runtime'),
        ).toHaveSize(1);
        expect(calls.at(-1)).toEqual({
            command: 'cancel_local_ai_request',
            payload: { requestId: 'request-1' },
        });
    });
});
