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
import { SystemTray } from './shared/services/system-tray';
import { User } from './shared/services/user';

export const appConfig: ApplicationConfig = {
    providers: [
        provideBrowserGlobalErrorListeners(),
        provideZoneChangeDetection({ eventCoalescing: true }),
        provideAppInitializer(async () => {
            const gameService = inject(Game);
            const systemTrayService = inject(SystemTray);
            const userService = inject(User);
            const { auto_detect_games } = userService.getSettings();

            // initialize system tray close handling based on user settings
            await systemTrayService
                .initializeCloseHandler()
                .catch((error) =>
                    console.error(
                        'Failed to initialize system tray close handling:',
                        error,
                    ),
                );

            // initialize game tracking based on user settings
            await gameService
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
