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
import { Startup } from './shared/services/startup';
import { SystemTray } from './shared/services/system-tray';
import { User } from './shared/services/user';

export const appConfig: ApplicationConfig = {
    providers: [
        provideBrowserGlobalErrorListeners(),
        provideZoneChangeDetection({ eventCoalescing: true }),
        provideAppInitializer(async () => {
            const gameService = inject(Game);
            const startupService = inject(Startup);
            const systemTrayService = inject(SystemTray);
            const userService = inject(User);
            const settings = userService.getSettings();

            // initialize system tray close handling based on user settings
            await systemTrayService
                .initializeCloseHandler()
                .catch((error) =>
                    console.error(
                        'Failed to initialize system tray close handling:',
                        error,
                    ),
                );

            // initialize the startup window based on user settings
            // show window on normal launches and keep background autostart launches hidden
            await startupService
                .initializeWindow(
                    settings.launch_in_background_on_system_startup,
                )
                .catch((error) =>
                    console.error(
                        'Failed to initialize startup window visibility:',
                        error,
                    ),
                );

            // synchronize the saved preference with the operating system for
            // launching the app on system startup
            await startupService
                .setLaunchOnSystemStartup(settings.launch_on_system_startup)
                .catch((error) =>
                    console.error(
                        'Failed to synchronize launch on system startup:',
                        error,
                    ),
                );

            // initialize game tracking based on user settings
            await gameService
                .initializeGameTracking(settings.auto_detect_games)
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
