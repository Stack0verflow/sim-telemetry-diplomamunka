import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';

@Injectable({
    providedIn: 'root',
})
export class Startup {
    initializeWindow(launchInBackground: boolean): Promise<void> {
        return invoke('initialize_startup_window', { launchInBackground });
    }

    setLaunchOnSystemStartup(enabled: boolean): Promise<void> {
        return invoke('set_launch_on_system_startup', { enabled });
    }
}
