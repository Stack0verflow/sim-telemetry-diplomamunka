import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AiChatMessage, AiChatWorkflowStatus } from '../interfaces/AiChat';
import { AiEngineError } from '../interfaces/LocalModel';
import { AiChat } from '../services/ai-chat';
import { AiChatPanel } from './ai-chat-panel';

class AiChatStub {
    readonly messages = signal<AiChatMessage[]>([]);
    readonly draft = signal('');
    readonly streamingText = signal('');
    readonly workflowStatus = signal<AiChatWorkflowStatus>('idle');
    readonly error = signal<AiEngineError | null>(null);
    readonly thinkingMode = signal(false);
    readonly isActive = signal(false);

    readonly send = jasmine.createSpy('send').and.resolveTo();
    readonly cancel = jasmine.createSpy('cancel').and.resolveTo();
    readonly clear = jasmine.createSpy('clear');
    readonly closePanel = jasmine.createSpy('closePanel');
    readonly setDraft = jasmine.createSpy('setDraft');
    readonly setThinkingMode = jasmine.createSpy('setThinkingMode');
}

describe('AiChatPanel', () => {
    let fixture: ComponentFixture<AiChatPanel>;
    let component: AiChatPanel;
    let chat: AiChatStub;

    beforeEach(async () => {
        chat = new AiChatStub();
        await TestBed.configureTestingModule({
            imports: [AiChatPanel],
            providers: [provideRouter([]), { provide: AiChat, useValue: chat }],
        }).compileComponents();
        fixture = TestBed.createComponent(AiChatPanel);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('renders the empty state and invokes the available controls', () => {
        expect(fixture.nativeElement.textContent).toContain(
            'Ask about your sessions',
        );
        expect(
            (
                fixture.nativeElement.querySelector(
                    '.send-button',
                ) as HTMLButtonElement
            ).disabled,
        ).toBeTrue();

        chat.draft.set('How was my pace?');
        fixture.detectChanges();
        (
            fixture.nativeElement.querySelector(
                '.send-button',
            ) as HTMLButtonElement
        ).click();
        expect(chat.send).toHaveBeenCalled();

        const toggleButton = fixture.nativeElement.querySelector(
            '#ai-chat-thinking-toggle button',
        ) as HTMLButtonElement;
        toggleButton.click();
        expect(chat.setThinkingMode).toHaveBeenCalledWith(true);

        (
            fixture.nativeElement.querySelector(
                'button[aria-label="Close AI chat"]',
            ) as HTMLButtonElement
        ).click();
        expect(chat.closePanel).toHaveBeenCalled();
    });

    it('renders messages, streaming output, active state, and errors', () => {
        chat.messages.set([
            {
                id: 'user-1',
                role: 'user',
                content: 'My question',
                state: 'complete',
            },
            {
                id: 'assistant-1',
                role: 'assistant',
                content: 'Failed answer',
                state: 'failed',
            },
            {
                id: 'assistant-2',
                role: 'assistant',
                content: 'Cancelled answer',
                state: 'cancelled',
            },
        ]);
        chat.streamingText.set('Streaming answer');
        chat.workflowStatus.set('thinking');
        chat.isActive.set(true);
        chat.error.set({
            code: 'model_not_installed',
            message: 'The local AI model is not installed.',
            retryable: false,
        });
        fixture.detectChanges();

        const text = fixture.nativeElement.textContent as string;
        expect(text).toContain('My question');
        expect(text).toContain('Failed answer');
        expect(text).toContain('Not answered');
        expect(text).toContain('Cancelled');
        expect(text).toContain('Streaming answer');
        expect(text).toContain('Thinking');
        expect(
            (
                fixture.nativeElement.querySelector(
                    '.chat-error a',
                ) as HTMLAnchorElement
            ).getAttribute('href'),
        ).toBe('/settings#local-llm-model');

        (
            fixture.nativeElement.querySelector(
                '.stop-button',
            ) as HTMLButtonElement
        ).click();
        expect(chat.cancel).toHaveBeenCalled();
        (
            fixture.nativeElement.querySelector(
                'button[aria-label="Clear AI chat conversation"]',
            ) as HTMLButtonElement
        ).click();
        expect(chat.clear).toHaveBeenCalled();

        chat.error.set({
            code: 'generation_failed',
            message: 'Generation failed.',
            retryable: true,
        });
        fixture.detectChanges();
        expect(fixture.nativeElement.querySelector('.chat-error a')).toBeNull();
    });

    it('forwards composer input and handles Enter without Shift', () => {
        component.onInput({
            target: { value: 'new draft' },
        } as unknown as Event);
        expect(chat.setDraft).toHaveBeenCalledWith('new draft');

        const enter = {
            key: 'Enter',
            shiftKey: false,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as KeyboardEvent;
        component.onComposerKeydown(enter);
        expect(enter.preventDefault).toHaveBeenCalled();
        expect(chat.send).toHaveBeenCalledTimes(1);

        component.onComposerKeydown({
            key: 'Enter',
            shiftKey: true,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as KeyboardEvent);
        component.onComposerKeydown({
            key: 'Escape',
            shiftKey: false,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as KeyboardEvent);
        expect(chat.send).toHaveBeenCalledTimes(1);

        component.stop();
        expect(chat.cancel).toHaveBeenCalled();
    });

    it('keeps focus on the composer after sending', () => {
        chat.draft.set('How was my pace?');
        fixture.detectChanges();
        const composer = fixture.nativeElement.querySelector(
            'textarea',
        ) as HTMLTextAreaElement;
        spyOn(composer, 'focus');

        component.send();

        expect(composer.focus).toHaveBeenCalled();

        chat.isActive.set(true);
        fixture.detectChanges();
        expect(composer.readOnly).toBeTrue();
        expect(composer.disabled).toBeFalse();
    });

    it('focuses the composer when the panel opens and after clearing history', () => {
        chat.messages.set([
            {
                id: 'user-1',
                role: 'user',
                content: 'My question',
                state: 'complete',
            },
        ]);
        fixture.detectChanges();
        const composer = fixture.nativeElement.querySelector(
            'textarea',
        ) as HTMLTextAreaElement;
        spyOn(composer, 'focus');

        component.ngAfterViewInit();
        expect(composer.focus).toHaveBeenCalledTimes(1);

        (
            fixture.nativeElement.querySelector(
                'button[aria-label="Clear AI chat conversation"]',
            ) as HTMLButtonElement
        ).click();

        expect(chat.clear).toHaveBeenCalled();
        expect(composer.focus).toHaveBeenCalledTimes(2);
    });

    it('provides text for every workflow status', () => {
        const expected = new Map<AiChatWorkflowStatus, string>([
            ['idle', ''],
            ['routing', 'Choosing the right data'],
            ['queued', 'Request queued'],
            ['loading', 'Loading local model'],
            ['retrieving_data', 'Reading local telemetry summaries'],
            ['thinking', 'Thinking'],
            ['responding', 'Responding'],
            ['cancelling', 'Stopping'],
            ['error', 'Response failed'],
        ]);

        for (const [status, text] of expected) {
            if (text) {
                expect(component.statusText(status)).toContain(text);
            } else {
                expect(component.statusText(status)).toBe('');
            }
        }
    });

    it('resizes horizontally by pointer while enforcing both bounds', () => {
        const host = fixture.nativeElement as HTMLElement;
        const handle = host.querySelector('.resize-handle') as HTMLElement;
        spyOn(host, 'getBoundingClientRect').and.returnValue({
            width: 420,
        } as DOMRect);
        spyOn(handle, 'setPointerCapture');
        spyOn(handle, 'hasPointerCapture').and.returnValue(true);
        spyOn(handle, 'releasePointerCapture');

        component.startResize({
            isPrimary: false,
            button: 0,
        } as PointerEvent);
        component.startResize({
            isPrimary: true,
            button: 1,
        } as PointerEvent);
        expect(component.isResizing()).toBeFalse();

        const start = {
            isPrimary: true,
            button: 0,
            pointerId: 7,
            clientX: 500,
            currentTarget: handle,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as PointerEvent;
        component.startResize(start);
        expect(component.isResizing()).toBeTrue();
        expect(handle.setPointerCapture).toHaveBeenCalledWith(7);

        component.resize({
            pointerId: 99,
            clientX: 300,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as PointerEvent);
        expect(component.panelWidth()).toBe(420);

        const move = {
            pointerId: 7,
            clientX: 400,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as PointerEvent;
        component.resize(move);
        expect(component.panelWidth()).toBe(520);
        expect(move.preventDefault).toHaveBeenCalled();

        component.resize({
            pointerId: 7,
            clientX: 2_000,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as PointerEvent);
        expect(component.panelWidth()).toBe(component.minimumPanelWidth());

        component.resize({
            pointerId: 7,
            clientX: -10_000,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as PointerEvent);
        expect(component.panelWidth()).toBe(component.maximumPanelWidth());

        component.finishResize({
            pointerId: 99,
            currentTarget: handle,
        } as unknown as PointerEvent);
        expect(component.isResizing()).toBeTrue();
        component.finishResize({
            pointerId: 7,
            currentTarget: handle,
        } as unknown as PointerEvent);
        expect(component.isResizing()).toBeFalse();
        expect(handle.releasePointerCapture).toHaveBeenCalledWith(7);

        (handle.hasPointerCapture as jasmine.Spy).and.returnValue(false);
        component.startResize({
            isPrimary: true,
            button: 0,
            pointerId: 8,
            clientX: 500,
            currentTarget: handle,
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as PointerEvent);
        component.finishResize({
            pointerId: 8,
            currentTarget: handle,
        } as unknown as PointerEvent);
        expect(handle.releasePointerCapture).toHaveBeenCalledTimes(1);
    });

    it('supports keyboard resizing and exposes an accessible separator', () => {
        const handle = fixture.nativeElement.querySelector(
            '.resize-handle',
        ) as HTMLElement;
        expect(handle.getAttribute('role')).toBe('separator');
        expect(handle.getAttribute('aria-orientation')).toBe('vertical');

        const press = (key: string): jasmine.Spy => {
            const preventDefault = jasmine.createSpy('preventDefault');
            component.onResizeHandleKeydown({
                key,
                preventDefault,
            } as unknown as KeyboardEvent);
            return preventDefault;
        };

        expect(press('ArrowLeft')).toHaveBeenCalled();
        expect(component.panelWidth()).toBe(444);
        expect(press('ArrowRight')).toHaveBeenCalled();
        expect(component.panelWidth()).toBe(420);
        expect(press('Home')).toHaveBeenCalled();
        expect(component.panelWidth()).toBe(component.minimumPanelWidth());
        expect(press('End')).toHaveBeenCalled();
        expect(component.panelWidth()).toBe(component.maximumPanelWidth());

        const ignored = press('Tab');
        expect(ignored).not.toHaveBeenCalled();
        component.onWindowResize();
        expect(component.panelWidth()).toBeLessThanOrEqual(
            component.maximumPanelWidth(),
        );
    });

    it('calculates available width for docked, menu, and detached layouts', () => {
        const host = fixture.nativeElement as HTMLElement;
        const parent = host.parentElement!;
        host.style.position = 'relative';

        component.onWindowResize();
        expect(component.maximumPanelWidth()).toBe(parent.clientWidth);

        const menu = document.createElement('app-menu');
        spyOn(menu, 'getBoundingClientRect').and.returnValue({
            width: 120,
        } as DOMRect);
        parent.insertBefore(menu, host);
        component.onWindowResize();
        expect(component.maximumPanelWidth()).toBe(parent.clientWidth - 120);
        menu.remove();

        const nextSibling = host.nextSibling;
        parent.removeChild(host);
        component.onWindowResize();
        expect(component.maximumPanelWidth()).toBe(
            document.documentElement.clientWidth,
        );
        parent.insertBefore(host, nextSibling);
    });
});
