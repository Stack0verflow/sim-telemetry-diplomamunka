import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { AiChatEvent } from '../interfaces/AiChat';
import { AiChat } from './ai-chat';

interface Deferred<T> {
    promise: Promise<T>;
    resolve: (value: T) => void;
    reject: (reason: unknown) => void;
}

interface WritableSignalLike<T> {
    set(value: T): void;
}

function deferred<T>(): Deferred<T> {
    let resolve!: (value: T) => void;
    let reject!: (reason: unknown) => void;
    const promise = new Promise<T>((resolvePromise, rejectPromise) => {
        resolve = resolvePromise;
        reject = rejectPromise;
    });
    return { promise, resolve, reject };
}

describe('AiChat', () => {
    let service: AiChat;
    let calls: Array<{ command: string; payload: Record<string, unknown> }>;
    let channelIds: number[];
    let channelIndexes: Map<number, number>;
    let sendHandler: (payload: Record<string, unknown>) => unknown;
    let cancelHandler: (payload: Record<string, unknown>) => unknown;
    let workflowSequence: number;

    /** Emits an event through one of the channels created by send(). */
    function emitChannel(event: AiChatEvent, channelPosition = -1): void {
        const position =
            channelPosition < 0
                ? channelIds.length + channelPosition
                : channelPosition;
        const channelId = channelIds[position];
        expect(channelId).toBeDefined();
        const internals = (
            window as unknown as {
                __TAURI_INTERNALS__: {
                    runCallback: (id: number, value: unknown) => void;
                };
            }
        ).__TAURI_INTERNALS__;
        const index = channelIndexes.get(channelId) ?? 0;
        channelIndexes.set(channelId, index + 1);
        internals.runCallback(channelId, { index, message: event });
    }

    /** Returns a writable signal for a private property of the service. */
    function privateSignal<T>(name: string): WritableSignalLike<T> {
        return (service as unknown as Record<string, unknown>)[
            name
        ] as WritableSignalLike<T>;
    }

    /** Sets a private property of the service to the given value. */
    function setPrivateValue<T>(name: string, value: T): void {
        (service as unknown as Record<string, unknown>)[name] = value;
    }

    beforeEach(() => {
        calls = [];
        channelIds = [];
        channelIndexes = new Map();
        workflowSequence = 0;
        sendHandler = () => `workflow-${++workflowSequence}`;
        cancelHandler = () => null;
        mockIPC((command, payload) => {
            const normalized = (payload ?? {}) as Record<string, unknown>;
            calls.push({ command, payload: normalized });
            if (command === 'send_ai_chat_message') {
                channelIds.push((normalized['onEvent'] as { id: number }).id);
                return sendHandler(normalized);
            }
            if (command === 'cancel_ai_chat_generation') {
                return cancelHandler(normalized);
            }
            return null;
        });
        TestBed.configureTestingModule({});
        service = TestBed.inject(AiChat);
    });

    afterEach(() => clearMocks());

    it('manages panel, draft, thinking, and inactive no-op state', async () => {
        expect(service.panelOpen()).toBeFalse();
        expect(service.thinkingMode()).toBeFalse();
        expect(service.isActive()).toBeFalse();

        service.togglePanel();
        expect(service.panelOpen()).toBeTrue();
        service.togglePanel();
        expect(service.panelOpen()).toBeFalse();
        service.openPanel();
        expect(service.panelOpen()).toBeTrue();
        service.closePanel();
        expect(service.panelOpen()).toBeFalse();

        service.setDraft('x'.repeat(4001));
        expect(service.draft().length).toBe(4000);
        service.setThinkingMode(true);
        expect(service.thinkingMode()).toBeTrue();

        service.setDraft('   ');
        await service.send();
        await service.cancel();
        expect(calls).toEqual([]);
    });

    it('sends completed history and applies status, deltas, and authoritative completion', async () => {
        service.setThinkingMode(true);
        service.setDraft('  Analyze my session  ');
        await service.send();

        expect(calls[0].command).toBe('send_ai_chat_message');
        expect(calls[0].payload['thinkingMode']).toBeTrue();
        expect(calls[0].payload['turns']).toEqual([
            { role: 'user', content: 'Analyze my session' },
        ]);
        expect(service.messages()[0]).toEqual(
            jasmine.objectContaining({
                id: 'chat-message-1',
                content: 'Analyze my session',
                state: 'pending',
            }),
        );
        expect(service.draft()).toBe('');
        expect(service.workflowStatus()).toBe('routing');
        expect(service.isActive()).toBeTrue();

        service.setThinkingMode(false);
        expect(service.thinkingMode()).toBeTrue();

        emitChannel({
            type: 'status',
            workflowId: 'different-workflow',
            status: 'loading',
        });
        expect(service.workflowStatus()).toBe('routing');
        emitChannel({
            type: 'status',
            workflowId: 'workflow-1',
            status: 'thinking',
        });
        emitChannel({
            type: 'text_delta',
            workflowId: 'workflow-1',
            text: 'Draft ',
        });
        emitChannel({
            type: 'text_delta',
            workflowId: 'workflow-1',
            text: 'answer',
        });
        expect(service.streamingText()).toBe('Draft answer');
        emitChannel({
            type: 'completed',
            workflowId: 'workflow-1',
            text: 'Final grounded answer',
            grounded: true,
            thinkingMode: true,
        });

        expect(service.streamingText()).toBe('');
        expect(service.isGrounded()).toBeTrue();
        expect(service.workflowStatus()).toBe('idle');
        expect(service.isActive()).toBeFalse();
        expect(service.messages()).toEqual([
            jasmine.objectContaining({
                id: 'chat-message-1',
                role: 'user',
                state: 'complete',
            }),
            jasmine.objectContaining({
                id: 'chat-message-2',
                role: 'assistant',
                content: 'Final grounded answer',
                state: 'complete',
                grounded: true,
            }),
        ]);

        service.setDraft('Follow-up');
        await service.send();
        expect(calls.at(-1)?.payload['turns']).toEqual([
            { role: 'user', content: 'Analyze my session' },
            { role: 'assistant', content: 'Final grounded answer' },
            { role: 'user', content: 'Follow-up' },
        ]);
    });

    it('handles error and cancellation events and excludes unanswered turns', async () => {
        service.setDraft('Failed question');
        await service.send();
        emitChannel({
            type: 'text_delta',
            workflowId: 'workflow-1',
            text: 'partial',
        });
        emitChannel({
            type: 'error',
            workflowId: 'workflow-1',
            error: {
                code: 'generation_failed',
                message: 'Generation failed.',
                retryable: true,
            },
        });
        expect(service.messages()[0].state).toBe('failed');
        expect(service.streamingText()).toBe('');
        expect(service.error()?.code).toBe('generation_failed');
        expect(service.workflowStatus()).toBe('error');

        service.setDraft('Cancelled question');
        await service.send();
        expect(calls.at(-1)?.payload['turns']).toEqual([
            { role: 'user', content: 'Cancelled question' },
        ]);
        emitChannel({
            type: 'text_delta',
            workflowId: 'workflow-2',
            text: 'partial',
        });
        emitChannel({ type: 'cancelled', workflowId: 'workflow-2' });
        expect(service.messages()[1].state).toBe('cancelled');
        expect(service.streamingText()).toBe('');
        expect(service.workflowStatus()).toBe('idle');
        expect(service.isActive()).toBeFalse();
    });

    it('cancels active and not-yet-identified workflows', async () => {
        const pending = deferred<string>();
        sendHandler = () => pending.promise;
        service.setDraft('Pending question');
        const sendPromise = service.send();

        await service.cancel();
        expect(service.workflowStatus()).toBe('cancelling');
        expect(
            calls.some((call) => call.command === 'cancel_ai_chat_generation'),
        ).toBeFalse();

        pending.resolve('workflow-pending');
        await sendPromise;
        expect(calls.at(-1)).toEqual({
            command: 'cancel_ai_chat_generation',
            payload: { workflowId: 'workflow-pending' },
        });

        emitChannel({ type: 'cancelled', workflowId: 'workflow-pending' });
        expect(service.messages()[0].state).toBe('cancelled');

        sendHandler = () => 'workflow-active';
        service.setDraft('Active question');
        await service.send();
        await service.cancel();
        expect(calls.at(-1)).toEqual({
            command: 'cancel_ai_chat_generation',
            payload: { workflowId: 'workflow-active' },
        });
    });

    it('buffers early events until the workflow ID is returned', async () => {
        const pending = deferred<string>();
        sendHandler = () => pending.promise;
        service.setDraft('Buffered question');
        const sendPromise = service.send();

        emitChannel({
            type: 'completed',
            workflowId: 'workflow-buffered',
            text: 'Buffered final answer',
            grounded: false,
            thinkingMode: false,
        });
        expect(service.messages()[0].state).toBe('pending');

        pending.resolve('workflow-buffered');
        await sendPromise;
        expect(service.messages().map((message) => message.content)).toEqual([
            'Buffered question',
            'Buffered final answer',
        ]);
        expect(service.isActive()).toBeFalse();
    });

    it('clears all conversation state, cancels active work, and preserves thinking', async () => {
        service.setThinkingMode(true);
        service.setDraft('Question');
        await service.send();
        service.setDraft('unsent draft');
        privateSignal<string>('streamingTextState').set('partial');
        privateSignal<boolean>('groundedState').set(true);
        privateSignal<unknown>('errorState').set({
            code: 'old_error',
            message: 'Old error',
            retryable: false,
        });

        service.clear();
        await Promise.resolve();

        expect(service.messages()).toEqual([]);
        expect(service.draft()).toBe('');
        expect(service.streamingText()).toBe('');
        expect(service.workflowStatus()).toBe('idle');
        expect(service.workflowId()).toBeNull();
        expect(service.isGrounded()).toBeFalse();
        expect(service.error()).toBeNull();
        expect(service.isActive()).toBeFalse();
        expect(service.thinkingMode()).toBeTrue();
        expect(calls.at(-1)).toEqual({
            command: 'cancel_ai_chat_generation',
            payload: { workflowId: 'workflow-1' },
        });

        service.clear();
        expect(service.messages()).toEqual([]);
    });

    it('cancels a late workflow and ignores its events after clear', async () => {
        const pending = deferred<string>();
        sendHandler = () => pending.promise;
        cancelHandler = () =>
            Promise.reject({
                code: 'cancel_failed',
                message: 'Could not cancel stale work.',
            });
        service.setDraft('Late question');
        const sendPromise = service.send();
        service.clear();

        emitChannel({
            type: 'completed',
            workflowId: 'workflow-late',
            text: 'Late answer',
            grounded: false,
            thinkingMode: false,
        });
        pending.resolve('workflow-late');
        await sendPromise;

        expect(calls.at(-1)?.command).toBe('cancel_ai_chat_generation');
        expect(service.messages()).toEqual([]);
        expect(service.streamingText()).toBe('');
        expect(service.error()).toBeNull();
    });

    it('ignores a stale send rejection after clear', async () => {
        const pending = deferred<string>();
        sendHandler = () => pending.promise;
        service.setDraft('Rejected late question');
        const sendPromise = service.send();
        service.clear();
        pending.reject(new Error('late rejection'));
        await sendPromise;

        expect(service.workflowStatus()).toBe('idle');
        expect(service.error()).toBeNull();
    });

    it('normalizes structured, Error, and unknown invocation failures', async () => {
        sendHandler = () =>
            Promise.reject({ code: 'chat_busy', message: 'Chat is busy.' });
        service.setDraft('First failure');
        await service.send();
        expect(service.error()).toEqual({
            code: 'chat_busy',
            message: 'Chat is busy.',
            retryable: false,
        });
        expect(service.messages()[0].state).toBe('failed');

        service.clear();
        sendHandler = () => Promise.reject(new Error('Runtime disconnected'));
        service.setDraft('Second failure');
        await service.send();
        expect(service.error()).toEqual({
            code: 'chat_error',
            message: 'Runtime disconnected',
            retryable: true,
        });

        service.clear();
        sendHandler = () => Promise.reject('unknown failure');
        service.setDraft('Third failure');
        await service.send();
        expect(service.error()).toEqual({
            code: 'chat_error',
            message: 'The AI chat request failed.',
            retryable: true,
        });
    });

    it('reports cancellation failures only for the current workflow', async () => {
        cancelHandler = () =>
            Promise.reject({
                code: 'cancel_failed',
                message: 'Cancellation failed.',
                retryable: true,
            });
        service.setDraft('Question');
        await service.send();
        await service.cancel();

        expect(service.error()).toEqual({
            code: 'cancel_failed',
            message: 'Cancellation failed.',
            retryable: true,
        });
        expect(service.isActive()).toBeTrue();
        emitChannel({ type: 'cancelled', workflowId: 'workflow-1' });
        expect(service.isActive()).toBeFalse();
    });

    it('defensively rejects an oversized internal draft', async () => {
        privateSignal<string>('draftState').set('x'.repeat(4001));
        await service.send();

        expect(service.error()).toEqual({
            code: 'invalid_history',
            message: 'Messages may contain at most 4000 characters.',
            retryable: false,
        });
        expect(calls).toEqual([]);
    });

    it('tolerates a terminal event when no pending message ID remains', async () => {
        service.setDraft('Question');
        await service.send();
        setPrivateValue('pendingUserMessageId', null);
        emitChannel({
            type: 'error',
            workflowId: 'workflow-1',
            error: {
                code: 'generation_failed',
                message: 'Failed.',
                retryable: false,
            },
        });

        expect(service.messages()[0].state).toBe('pending');
        expect(service.workflowStatus()).toBe('error');
    });
});
