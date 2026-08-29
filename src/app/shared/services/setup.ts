import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Setup as SetupInterface } from '../../shared/interfaces/Setup';

@Injectable({
    providedIn: 'root',
})
export class Setup {
    getAllSetups(): Promise<SetupInterface[]> {
        return invoke('get_all_setups');
    }
}
