import { Injectable } from '@angular/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { User } from './user';

@Injectable({
    providedIn: 'root',
})
export class SystemTray {
    initialized = false;

    constructor(private userService: User) {}

    // initialize the system tray close handler to minimize the app to the system tray instead of closing it
    // this method should be called once during the app initialization
    async initializeCloseHandler(): Promise<void> {
        // if the system tray close handler has already been initialized, do nothing
        if (this.initialized) {
            return;
        }

        const appWindow = getCurrentWindow();

        await appWindow.onCloseRequested((event) => {
            const { minimize_to_system_tray } = this.userService.getSettings();

            // if the user has disabled the minimize to system tray option,
            // do nothing and allow the app to close
            if (!minimize_to_system_tray) {
                return;
            }

            // prevent the app from closing and minimize it to the system tray instead
            event.preventDefault();
            void appWindow
                .hide()
                .catch((error) =>
                    console.error(
                        'Failed to hide the app in the system tray:',
                        error,
                    ),
                );
        });

        this.initialized = true;
    }
}
