import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import {
    Setup as SetupInterface,
    SetupSyncMetadataUpdate,
} from '../../shared/interfaces/Setup';

@Injectable({
    providedIn: 'root',
})
export class Setup {
    getAllSetups(): Promise<SetupInterface[]> {
        return invoke('get_all_setups');
    }

    /**
     * Updates the synchronization metadata for a list of setups.
     *
     * @param updates A list of setup synchronization metadata updates to apply.
     * @returns A promise that resolves when the updates have been applied.
     */
    updateSyncMetadata(updates: SetupSyncMetadataUpdate[]): Promise<void> {
        return invoke('update_setup_sync_metadata', { updates });
    }
}
