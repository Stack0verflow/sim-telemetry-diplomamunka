import { computed, Injectable, Signal, signal } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';
import {
    AiChatEvent,
    AiChatMessage,
    AiChatTurn,
    AiChatWorkflowStatus,
} from '../interfaces/AiChat';
import { AiEngineError } from '../interfaces/LocalModel';

/** Maximum number of characters allowed in a user message input. */
const MAX_USER_MESSAGE_CHARS = 4000;

@Injectable({ providedIn: 'root' })
export class AiChat {
    private readonly panelOpenState = signal(false);
    private readonly messagesState = signal<AiChatMessage[]>([]);
    private readonly draftState = signal('');
    private readonly streamingTextState = signal('');
    private readonly workflowStatusState = signal<AiChatWorkflowStatus>('idle');
    private readonly workflowIdState = signal<string | null>(null);
    private readonly groundedState = signal(false);
    private readonly thinkingModeState = signal(false);
    private readonly errorState = signal<AiEngineError | null>(null);
    private readonly requestPendingState = signal(false);

    private sendAttempt = 0;
    private messageSequence = 0;
    private pendingUserMessageId: string | null = null;
    private cancelWhenReady = false;

    readonly panelOpen: Signal<boolean> = this.panelOpenState.asReadonly();
    readonly messages: Signal<AiChatMessage[]> =
        this.messagesState.asReadonly();
    readonly draft: Signal<string> = this.draftState.asReadonly();
    readonly streamingText: Signal<string> =
        this.streamingTextState.asReadonly();
    readonly workflowStatus: Signal<AiChatWorkflowStatus> =
        this.workflowStatusState.asReadonly();
    readonly workflowId: Signal<string | null> =
        this.workflowIdState.asReadonly();
    readonly isGrounded: Signal<boolean> = this.groundedState.asReadonly();
    readonly thinkingMode: Signal<boolean> =
        this.thinkingModeState.asReadonly();
    readonly error: Signal<AiEngineError | null> = this.errorState.asReadonly();
    readonly isActive = computed(
        () => this.requestPendingState() || this.workflowIdState() !== null,
    );

    togglePanel(): void {
        this.panelOpenState.update((open) => !open);
    }

    openPanel(): void {
        this.panelOpenState.set(true);
    }

    closePanel(): void {
        this.panelOpenState.set(false);
    }

    setDraft(value: string): void {
        this.draftState.set(value.slice(0, MAX_USER_MESSAGE_CHARS));
    }

    /** Enables or disables the thinking mode for the AI chat. */
    setThinkingMode(enabled: boolean): void {
        if (!this.isActive()) {
            this.thinkingModeState.set(enabled);
        }
    }

    /** Sends the current draft as a new user message and initiates the AI chat workflow. */
    async send(): Promise<void> {
        const content = this.draftState().trim();
        if (!content || this.isActive()) {
            return;
        }

        if (content.length > MAX_USER_MESSAGE_CHARS) {
            this.errorState.set({
                code: 'invalid_history',
                message: 'Messages may contain at most 4000 characters.',
                retryable: false,
            });
            return;
        }

        const turns = this.completedTurns();
        turns.push({ role: 'user', content });
        const pendingMessage: AiChatMessage = {
            id: this.nextMessageId(),
            role: 'user',
            content,
            state: 'pending',
        };
        this.pendingUserMessageId = pendingMessage.id;
        this.messagesState.update((messages) => [...messages, pendingMessage]);
        this.draftState.set('');
        this.streamingTextState.set('');
        this.groundedState.set(false);
        this.errorState.set(null);
        this.workflowStatusState.set('routing');
        this.requestPendingState.set(true);
        this.cancelWhenReady = false;

        const attempt = ++this.sendAttempt;
        const bufferedEvents: AiChatEvent[] = [];
        const onEvent = new Channel<AiChatEvent>();
        onEvent.onmessage = (event) => {
            if (attempt !== this.sendAttempt) {
                return;
            }
            if (!this.workflowIdState()) {
                bufferedEvents.push(event);
                return;
            }
            this.applyEvent(event);
        };

        try {
            const workflowId = await invoke<string>('send_ai_chat_message', {
                turns,
                thinkingMode: this.thinkingModeState(),
                onEvent,
            });

            if (attempt !== this.sendAttempt) {
                await this.cancelWorkflow(workflowId);
                return;
            }

            this.workflowIdState.set(workflowId);
            this.requestPendingState.set(false);
            for (const event of bufferedEvents) {
                this.applyEvent(event);
            }

            if (this.cancelWhenReady && this.workflowIdState() === workflowId) {
                await this.cancelWorkflow(workflowId);
            }
        } catch (error) {
            if (attempt !== this.sendAttempt) {
                return;
            }

            this.requestPendingState.set(false);
            this.workflowIdState.set(null);
            this.workflowStatusState.set('error');
            this.errorState.set(this.normalizeError(error));
            this.markPendingMessage('failed');
        }
    }

    /** Cancels the active workflow if any. */
    async cancel(): Promise<void> {
        if (!this.isActive()) {
            return;
        }

        this.workflowStatusState.set('cancelling');
        const workflowId = this.workflowIdState();
        if (!workflowId) {
            this.cancelWhenReady = true;
            return;
        }
        await this.cancelWorkflow(workflowId);
    }

    /** Clears the chat state, including messages, draft and workflow status. */
    clear(): void {
        const workflowId = this.workflowIdState();
        ++this.sendAttempt;
        this.messagesState.set([]);
        this.draftState.set('');
        this.streamingTextState.set('');
        this.workflowStatusState.set('idle');
        this.workflowIdState.set(null);
        this.groundedState.set(false);
        this.errorState.set(null);
        this.requestPendingState.set(false);
        this.pendingUserMessageId = null;
        this.cancelWhenReady = false;

        if (workflowId) {
            void this.cancelWorkflow(workflowId);
        }
    }

    /** Applies an incoming AI chat event to update the chat state. */
    private applyEvent(event: AiChatEvent): void {
        if (event.workflowId !== this.workflowIdState()) {
            return;
        }

        switch (event.type) {
            case 'status':
                this.workflowStatusState.set(event.status);
                break;
            case 'text_delta':
                this.streamingTextState.update((text) => text + event.text);
                break;
            case 'completed':
                this.markPendingMessage('complete');
                this.messagesState.update((messages) => [
                    ...messages,
                    {
                        id: this.nextMessageId(),
                        role: 'assistant',
                        content: event.text,
                        state: 'complete',
                        grounded: event.grounded,
                    },
                ]);
                this.streamingTextState.set('');
                this.groundedState.set(event.grounded);
                this.finishWorkflow('idle');
                break;
            case 'cancelled':
                this.markPendingMessage('cancelled');
                this.streamingTextState.set('');
                this.finishWorkflow('idle');
                break;
            case 'error':
                this.markPendingMessage('failed');
                this.streamingTextState.set('');
                this.errorState.set(event.error);
                this.finishWorkflow('error');
                break;
        }
    }

    /** Marks the workflow as finished and resets relevant state. */
    private finishWorkflow(status: AiChatWorkflowStatus): void {
        this.workflowStatusState.set(status);
        this.workflowIdState.set(null);
        this.requestPendingState.set(false);
        this.cancelWhenReady = false;
        this.pendingUserMessageId = null;
    }

    /** Returns an array of completed chat turns. */
    private completedTurns(): AiChatTurn[] {
        return this.messagesState()
            .filter((message) => message.state === 'complete')
            .map(({ role, content }) => ({ role, content }));
    }

    /** Updates the state of the pending user message with the specified state. */
    private markPendingMessage(
        state: 'complete' | 'failed' | 'cancelled',
    ): void {
        const pendingId = this.pendingUserMessageId;
        if (!pendingId) {
            return;
        }

        this.messagesState.update((messages) =>
            messages.map((message) =>
                message.id === pendingId ? { ...message, state } : message,
            ),
        );
    }

    /** Cancels the workflow with the specified ID by invoking the backend command. */
    private async cancelWorkflow(workflowId: string): Promise<void> {
        try {
            await invoke<void>('cancel_ai_chat_generation', { workflowId });
        } catch (error) {
            if (workflowId === this.workflowIdState()) {
                this.errorState.set(this.normalizeError(error));
            }
        }
    }

    /** Normalizes the given error into an `AiEngineError` object. */
    private normalizeError(error: unknown): AiEngineError {
        if (
            typeof error === 'object' &&
            error !== null &&
            'code' in error &&
            'message' in error
        ) {
            return {
                code: String(error.code),
                message: String(error.message),
                retryable:
                    'retryable' in error ? Boolean(error.retryable) : false,
            };
        }
        return {
            code: 'chat_error',
            message:
                error instanceof Error
                    ? error.message
                    : 'The AI chat request failed.',
            retryable: true,
        };
    }

    /** Returns the next unique message ID. */
    private nextMessageId(): string {
        this.messageSequence += 1;
        return `chat-message-${this.messageSequence}`;
    }
}
