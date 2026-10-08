import {
    afterNextRender,
    ApplicationConfig,
    inject,
    provideBrowserGlobalErrorListeners,
    provideAppInitializer,
    provideZoneChangeDetection,
} from '@angular/core';
import { provideRouter, withInMemoryScrolling } from '@angular/router';
import { provideHttpClient } from '@angular/common/http';

import { routes } from './app.routes';
import { AppInitialization } from './shared/services/app-initialization';
import { User } from './shared/services/user';

export const appConfig: ApplicationConfig = {
    providers: [
        provideBrowserGlobalErrorListeners(),
        provideHttpClient(),
        provideZoneChangeDetection({ eventCoalescing: true }),
        provideAppInitializer(() => {
            const appInitialization = inject(AppInitialization);
            const userService = inject(User);
            const settings = userService.getSettings();

            // Tauri creates the window hidden, so start initialization after
            // the loading screen has painted so it is the first visible frame
            afterNextRender(() => {
                void appInitialization.initialize(settings);
            });
        }),
        provideRouter(
            routes,
            withInMemoryScrolling({
                scrollPositionRestoration: 'enabled',
            }),
        ),
    ],
};
