import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { TrackLayout as TrackLayoutInterface } from '../../shared/interfaces/TrackLayout';

@Injectable({
    providedIn: 'root',
})
export class TrackLayout {
    getAllTrackLayouts(): Promise<TrackLayoutInterface[]> {
        return invoke('get_all_track_layouts');
    }
}
