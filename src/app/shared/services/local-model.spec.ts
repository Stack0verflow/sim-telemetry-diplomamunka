import { TestBed } from '@angular/core/testing';
import { Channel } from '@tauri-apps/api/core';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import {
    LocalAiHealthCheckResult,
    LocalAiRuntimeInfo,
    LocalModelCatalogInfo,
    LocalModelInfo,
    ModelInstallEvent,
} from '../interfaces/LocalModel';
import { LocalModel } from './local-model';

describe('LocalModel', () => {
    let service: LocalModel;
    let calls: Array<{ command: string; payload?: Record<string, unknown> }>;
    let selectedModelId: string;

    const modelInfo: LocalModelInfo = {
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
        expected_size_bytes: 100,
        installed_size_bytes: null,
        downloaded_bytes: 0,
        available_space_bytes: 1000,
        install_directory: 'C:\\ai\\models\\qwen3.5-4b-q4-k-m',
        model_path: 'C:\\ai\\models\\qwen3.5-4b-q4-k-m\\Qwen3.5-4B-Q4_K_M.gguf',
        installed_at: null,
        status: 'not_installed',
    };
    const lightweight: LocalModelInfo = {
        ...modelInfo,
        model_id: 'qwen3.5-2b-q4-k-m',
        tier: 'lightweight',
        display_name: 'Qwen3.5-2B',
        parameter_count: '2B',
        install_directory: 'C:\\ai\\models\\qwen3.5-2b-q4-k-m',
        model_path: 'C:\\ai\\models\\qwen3.5-2b-q4-k-m\\Qwen3.5-2B-Q4_K_M.gguf',
    };
    const large: LocalModelInfo = {
        ...modelInfo,
        model_id: 'qwen3.5-9b-q4-k-m',
        tier: 'large',
        display_name: 'Qwen3.5-9B',
        parameter_count: '9B',
        install_directory: 'C:\\ai\\models\\qwen3.5-9b-q4-k-m',
        model_path: 'C:\\ai\\models\\qwen3.5-9b-q4-k-m\\Qwen3.5-9B-Q4_K_M.gguf',
    };
    const catalog: LocalModelCatalogInfo = {
        selected_model_id: modelInfo.model_id,
        install_base_directory: 'C:\\',
        models: [lightweight, modelInfo, large],
    };
    const runtimeInfo: LocalAiRuntimeInfo = {
        status: 'unloaded',
        modelId: modelInfo.model_id,
        modelRevision: modelInfo.source_revision,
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

    beforeEach(() => {
        calls = [];
        selectedModelId = modelInfo.model_id;
        mockIPC(
            (command, payload) => {
                const commandPayload = payload as
                    | Record<string, unknown>
                    | undefined;
                calls.push({ command, payload: commandPayload });

                if (command === 'install_local_model') {
                    const modelId = commandPayload?.['modelId'];
                    const onEvent = commandPayload?.[
                        'onEvent'
                    ] as Channel<ModelInstallEvent>;
                    onEvent.onmessage?.({
                        model_id: String(modelId),
                        status: 'downloading',
                        downloaded_bytes: 50,
                        total_bytes: 100,
                    });
                    return {
                        ...catalog,
                        selected_model_id: selectedModelId,
                        models: catalog.models.map((model) =>
                            model.model_id === modelId
                                ? {
                                      ...model,
                                      status: 'installed',
                                      installed_size_bytes:
                                          model.expected_size_bytes,
                                  }
                                : model,
                        ),
                    } satisfies LocalModelCatalogInfo;
                }

                if (command === 'get_local_models') {
                    return {
                        ...catalog,
                        selected_model_id: selectedModelId,
                    } satisfies LocalModelCatalogInfo;
                }
                if (command === 'get_local_ai_runtime_info') return runtimeInfo;
                if (command === 'configure_local_ai_runtime')
                    return runtimeInfo;
                if (command === 'test_local_ai_runtime') return healthCheck;
                if (command === 'cancel_local_ai_request') return runtimeInfo;
                if (command === 'select_folder') return 'D:\\AI Storage';
                if (command === 'set_local_model_installation_base') {
                    return {
                        ...catalog,
                        install_base_directory: 'D:\\AI Storage',
                    } satisfies LocalModelCatalogInfo;
                }
                if (command === 'select_local_model') {
                    selectedModelId = String(commandPayload?.['modelId']);
                    return {
                        ...catalog,
                        selected_model_id: selectedModelId,
                    } satisfies LocalModelCatalogInfo;
                }

                return catalog;
            },
            { shouldMockEvents: true },
        );
        TestBed.configureTestingModule({});
        service = TestBed.inject(LocalModel);
    });

    afterEach(() => clearMocks());

    it('loads the catalogue and derives the selected model', async () => {
        expect(service.selectedModel()).toBeNull();
        const loaded = await service.refreshModels();
        expect(loaded).toEqual(catalog);
        expect(service.modelCatalog()).toEqual(catalog);
        expect(service.selectedModel()).toEqual(modelInfo);
        expect(calls[0]).toEqual({ command: 'get_local_models', payload: {} });
    });

    it('forwards model IDs for install, cancel and uninstall commands', async () => {
        await service.refreshModels();
        await service.install(lightweight.model_id);
        await service.cancelInstallation(lightweight.model_id);
        await service.uninstall(lightweight.model_id);

        const modelCalls = calls.filter((call) =>
            [
                'install_local_model',
                'cancel_local_model_install',
                'uninstall_local_model',
            ].includes(call.command),
        );
        expect(modelCalls.map((call) => call.payload?.['modelId'])).toEqual([
            lightweight.model_id,
            lightweight.model_id,
            lightweight.model_id,
        ]);
        expect(modelCalls[0].payload?.['onEvent']).toBeDefined();
    });

    it('routes 9B installation progress only to the 9B model', async () => {
        await service.refreshModels();
        const install = service.install(large.model_id);
        expect(
            service
                .modelCatalog()
                ?.models.find((model) => model.model_id === large.model_id)
                ?.downloaded_bytes,
        ).toBe(50);
        expect(service.selectedModel()?.downloaded_bytes).toBe(0);
        expect(
            service
                .modelCatalog()
                ?.models.find(
                    (model) => model.model_id === lightweight.model_id,
                )?.downloaded_bytes,
        ).toBe(0);
        await install;
    });

    it('deduplicates one installation and rejects a concurrent different model', async () => {
        await service.refreshModels();
        const first = service.install(lightweight.model_id);
        expect(service.install(lightweight.model_id)).toBe(first);

        await expectAsync(service.install(large.model_id)).toBeRejectedWith(
            jasmine.objectContaining({ code: 'operation_in_progress' }),
        );
        await first;
        expect(
            calls.filter((call) => call.command === 'install_local_model'),
        ).toHaveSize(1);
    });

    it('selects a model and persists the shared installation base', async () => {
        await service.refreshModels();
        await service.selectModel(lightweight.model_id);
        expect(service.selectedModel()?.model_id).toBe(lightweight.model_id);
        expect(
            calls.filter((call) => call.command === 'get_local_models').length,
        ).toBeGreaterThan(1);
        expect(
            calls.some((call) => call.command === 'get_local_ai_runtime_info'),
        ).toBeTrue();

        expect(await service.selectInstallationBase('C:\\')).toBe(
            'D:\\AI Storage',
        );
        const updated = await service.setInstallationBase('D:\\AI Storage');
        expect(updated.install_base_directory).toBe('D:\\AI Storage');
        expect(service.modelCatalog()).toEqual(updated);
    });

    it('keeps installation and runtime state independent and handles runtime events', async () => {
        await service.refreshModels();
        await service.refreshRuntimeInfo();
        await emit('local_ai_runtime_status_changed', {
            ...runtimeInfo,
            status: 'generating',
            activeRequestId: 'request-1',
        });
        await Promise.resolve();
        expect(service.selectedModel()).toEqual(modelInfo);
        expect(service.runtimeInfo()?.status).toBe('generating');
        expect(service.runtimeInfo()?.activeRequestId).toBe('request-1');
    });

    it('configures hardware acceleration and stores the returned runtime state', async () => {
        await expectAsync(service.configureRuntime(false)).toBeResolvedTo(
            runtimeInfo,
        );
        expect(service.runtimeInfo()).toEqual(runtimeInfo);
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

    it('provides distinct messages for actionable model errors', () => {
        expect(
            service.getErrorMessage(
                { code: 'runtime_busy', message: '' },
                'fallback',
            ),
        ).toContain('active AI request');
        expect(
            service.getErrorMessage(
                { code: 'model_not_installed', message: '' },
                'fallback',
            ),
        ).toContain('Install the model');
        expect(
            service.getErrorMessage(
                { code: 'insufficient_space', message: '' },
                'fallback',
            ),
        ).toContain('free disk space');
    });
});
