import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Track as TrackInterface } from '../../shared/interfaces/Track';

@Injectable({
    providedIn: 'root',
})
export class Track {
    getAllTracks(): Promise<TrackInterface[]> {
        return invoke('get_all_tracks');
    }
}
