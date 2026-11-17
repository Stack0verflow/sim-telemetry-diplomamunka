import { DOCUMENT } from '@angular/common';
import { afterNextRender, Component, inject, Injector } from '@angular/core';
import { NavigationEnd, Router, RouterOutlet, Scroll } from '@angular/router';
import { MatProgressSpinnerModule } from '@angular/material/progress-spinner';
import { filter, take } from 'rxjs';
import { Menu } from './shared/menu/menu';
import { AppInitialization } from './shared/services/app-initialization';
import { AiChatPanel } from './shared/ai-chat-panel/ai-chat-panel';
import { AiChat } from './shared/services/ai-chat';

@Component({
    selector: 'app-root',
    imports: [RouterOutlet, MatProgressSpinnerModule, Menu, AiChatPanel],
    templateUrl: './app.component.html',
    styleUrl: './app.component.scss',
})
export class AppComponent {
    readonly appInitialization = inject(AppInitialization);
    readonly aiChat = inject(AiChat);
    readonly router = inject(Router);
    private readonly document = inject(DOCUMENT);
    private readonly injector = inject(Injector);

    constructor() {
        // the dashboard page keeps the startup overlay visible until its own data is ready
        // other initial routes can be revealed once startup finishes
        this.router.events
            .pipe(
                filter(
                    (event): event is NavigationEnd =>
                        event instanceof NavigationEnd,
                ),
                take(1),
            )
            .subscribe((event) => {
                const path = event.urlAfterRedirects.split(/[?#]/, 1)[0];

                // call the finishLoading method if the current route is not the dashboard,
                // as only the dashboard has its own loading logic
                if (path !== '/dashboard') {
                    this.appInitialization.finishLoading();
                }
            });

        // listen for scroll events to handle anchor navigation
        this.router.events
            .pipe(filter((event): event is Scroll => event instanceof Scroll))
            .subscribe((event) => {
                // if there is no anchor, do nothing
                if (!event.anchor) {
                    return;
                }

                // if there is an anchor, scroll to it after the next render
                const anchor = event.anchor;
                afterNextRender(
                    () => {
                        this.document.getElementById(anchor)?.scrollIntoView({
                            behavior: 'smooth',
                            block: 'start',
                        });
                    },
                    { injector: this.injector },
                );
            });
    }
}
