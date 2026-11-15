import {
    AfterViewInit,
    afterNextRender,
    Component,
    computed,
    effect,
    ElementRef,
    HostListener,
    inject,
    Injector,
    signal,
    ViewChild,
} from '@angular/core';
import { RouterLink } from '@angular/router';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressSpinnerModule } from '@angular/material/progress-spinner';
import { MatSlideToggleModule } from '@angular/material/slide-toggle';
import { AiChat } from '../services/ai-chat';
import { AiChatWorkflowStatus } from '../interfaces/AiChat';

const DEFAULT_PANEL_WIDTH = 420;
const MINIMUM_PANEL_WIDTH = 360;
const KEYBOARD_RESIZE_STEP = 24;

@Component({
    selector: 'app-ai-chat-panel',
    imports: [
        RouterLink,
        MatButtonModule,
        MatIconModule,
        MatProgressSpinnerModule,
        MatSlideToggleModule,
    ],
    host: {
        '[style.width.px]': 'panelWidth()',
        '[style.flex-basis.px]': 'panelWidth()',
        '[class.resizing]': 'isResizing()',
    },
    templateUrl: './ai-chat-panel.html',
    styleUrl: './ai-chat-panel.scss',
})
export class AiChatPanel implements AfterViewInit {
    @ViewChild('messageLog') messageLog?: ElementRef<HTMLElement>;
    @ViewChild('messageInput') messageInput?: ElementRef<HTMLTextAreaElement>;

    readonly chat = inject(AiChat);
    readonly panelWidth = signal(DEFAULT_PANEL_WIDTH);
    readonly maximumPanelWidth = signal(DEFAULT_PANEL_WIDTH);
    readonly minimumPanelWidth = computed(() =>
        Math.min(MINIMUM_PANEL_WIDTH, this.maximumPanelWidth()),
    );
    readonly isResizing = signal(false);

    private readonly injector = inject(Injector);
    private readonly hostElement = inject<ElementRef<HTMLElement>>(ElementRef);
    private activeResize?: {
        pointerId: number;
        startX: number;
        startWidth: number;
    };

    constructor() {
        // scrolls the message log to the bottom whenever chat messages or streaming text change
        effect(() => {
            this.chat.messages();
            this.chat.streamingText();
            this.chat.workflowStatus();
            afterNextRender(
                () => {
                    const element = this.messageLog?.nativeElement;
                    if (element) {
                        element.scrollTop = element.scrollHeight;
                    }
                },
                { injector: this.injector },
            );
        });

        afterNextRender(() => this.constrainPanelWidth(), {
            injector: this.injector,
        });
    }

    ngAfterViewInit(): void {
        this.focusMessageInput();
    }

    /** Starts resizing from the panel's left edge. */
    startResize(event: PointerEvent): void {
        if (!event.isPrimary || event.button !== 0) {
            return;
        }

        this.constrainPanelWidth();
        const currentWidth =
            this.hostElement.nativeElement.getBoundingClientRect().width;
        this.panelWidth.set(this.clampPanelWidth(currentWidth));
        this.activeResize = {
            pointerId: event.pointerId,
            startX: event.clientX,
            startWidth: currentWidth,
        };
        this.isResizing.set(true);
        (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
        event.preventDefault();
    }

    /** Updates the width while the resize handle owns the pointer. */
    resize(event: PointerEvent): void {
        if (this.activeResize?.pointerId !== event.pointerId) {
            return;
        }

        const horizontalMovement = this.activeResize.startX - event.clientX;
        this.panelWidth.set(
            this.clampPanelWidth(
                this.activeResize.startWidth + horizontalMovement,
            ),
        );
        event.preventDefault();
    }

    /** Finishes the current pointer resize operation. */
    finishResize(event: PointerEvent): void {
        if (this.activeResize?.pointerId !== event.pointerId) {
            return;
        }

        const handle = event.currentTarget as HTMLElement;
        if (handle.hasPointerCapture(event.pointerId)) {
            handle.releasePointerCapture(event.pointerId);
        }
        this.activeResize = undefined;
        this.isResizing.set(false);
    }

    /** Supports horizontal resizing from the keyboard-accessible separator. */
    onResizeHandleKeydown(event: KeyboardEvent): void {
        this.constrainPanelWidth();
        let nextWidth: number | undefined;
        switch (event.key) {
            case 'ArrowLeft':
                nextWidth = this.panelWidth() + KEYBOARD_RESIZE_STEP;
                break;
            case 'ArrowRight':
                nextWidth = this.panelWidth() - KEYBOARD_RESIZE_STEP;
                break;
            case 'Home':
                nextWidth = MINIMUM_PANEL_WIDTH;
                break;
            case 'End':
                nextWidth = this.maximumPanelWidth();
                break;
            default:
                return;
        }

        this.panelWidth.set(this.clampPanelWidth(nextWidth));
        event.preventDefault();
    }

    @HostListener('window:resize')
    onWindowResize(): void {
        this.constrainPanelWidth();
    }

    send(): void {
        void this.chat.send();
        this.focusMessageInput();
    }

    clear(): void {
        this.chat.clear();
        this.focusMessageInput();
    }

    stop(): void {
        void this.chat.cancel();
    }

    onInput(event: Event): void {
        this.chat.setDraft((event.target as HTMLTextAreaElement).value);
    }

    /** Sends the current draft when the Enter key is pressed without the Shift key. */
    onComposerKeydown(event: KeyboardEvent): void {
        if (event.key === 'Enter' && !event.shiftKey) {
            event.preventDefault();
            this.send();
        }
    }

    statusText(status: AiChatWorkflowStatus): string {
        switch (status) {
            case 'routing':
                return 'Choosing the right data…';
            case 'queued':
                return 'Request queued…';
            case 'loading':
                return 'Loading local model…';
            case 'retrieving_data':
                return 'Reading local telemetry summaries…';
            case 'thinking':
                return 'Thinking…';
            case 'responding':
                return 'Responding…';
            case 'cancelling':
                return 'Stopping…';
            case 'error':
                return 'Response failed';
            default:
                return '';
        }
    }

    private constrainPanelWidth(): void {
        this.maximumPanelWidth.set(this.availablePanelWidth());
        this.panelWidth.update((width) => this.clampPanelWidth(width));
    }

    private focusMessageInput(): void {
        this.messageInput?.nativeElement.focus();
    }

    private clampPanelWidth(width: number): number {
        const maximumWidth = this.maximumPanelWidth();
        return Math.round(
            Math.min(maximumWidth, Math.max(this.minimumPanelWidth(), width)),
        );
    }

    private availablePanelWidth(): number {
        const host = this.hostElement.nativeElement;
        const document = host.ownerDocument;
        const viewportWidth = document.documentElement.clientWidth;
        const view = document.defaultView;

        if (!view || view.getComputedStyle(host).position === 'fixed') {
            return viewportWidth;
        }

        const parent = host.parentElement;
        if (!parent || parent.clientWidth === 0) {
            return viewportWidth;
        }

        const menu = Array.from(parent.children).find(
            (element) => element.tagName.toLowerCase() === 'app-menu',
        );
        const menuWidth = menu?.getBoundingClientRect().width ?? 0;
        return Math.max(1, Math.floor(parent.clientWidth - menuWidth));
    }
}
