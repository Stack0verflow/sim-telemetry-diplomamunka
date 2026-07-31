import {
    ApplicationConfig,
    inject,
    provideBrowserGlobalErrorListeners,
    provideAppInitializer,
    provideZoneChangeDetection,
} from '@angular/core';
import { provideRouter, withInMemoryScrolling } from '@angular/router';

import { routes } from './app.routes';
import { Game } from './shared/services/game';
import { User } from './shared/services/user';

export const appConfig: ApplicationConfig = {
    providers: [
        provideBrowserGlobalErrorListeners(),
        provideZoneChangeDetection({ eventCoalescing: true }),
        provideAppInitializer(() => {
            const gameService = inject(Game);
            const userService = inject(User);
            const { auto_detect_games } = userService.getSettings();

            return gameService
                .initializeGameTracking(auto_detect_games)
                .catch((error) =>
                    console.error('Failed to initialize game tracking:', error),
                );
        }),
        provideRouter(
            routes,
            withInMemoryScrolling({
                anchorScrolling: 'enabled',
                scrollPositionRestoration: 'enabled',
            }),
        ),
    ],
};
