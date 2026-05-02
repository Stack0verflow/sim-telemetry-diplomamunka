import { Component, Input, OnInit } from '@angular/core';
import { DailyChallenge } from '../../interfaces/DailyChallenge';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { Track } from '../../interfaces/Track';
import { TrackLayout } from '../../interfaces/TrackLayout';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';

@Component({
    selector: 'app-challenge-card',
    imports: [MatIconModule, MatProgressBarModule],
    templateUrl: './challenge-card.html',
    styleUrl: './challenge-card.scss',
})
export class ChallengeCard implements OnInit {
    @Input() challenge!: DailyChallenge;
    @Input() customClassList?: string = '';

    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];

    constructor(
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
    ) {}

    ngOnInit(): void {
        this.loadInitialData();
    }

    async loadInitialData(): Promise<void> {
        [this.tracks, this.trackLayouts] = await Promise.all([
            this.trackService.getAllTracks(),
            this.trackLayoutService.getAllTrackLayouts(),
        ]);
    }

    getProgressBarValue(returnRounded: boolean = false): number {
        const progressBarValue =
            (this.challenge.current_value / this.challenge.target_value) * 100;

        if (returnRounded) {
            return Math.round(progressBarValue);
        }

        return progressBarValue;
    }

    getTrackName(): string {
        const trackLayout = this.trackLayouts.find(
            (t) => t.id === this.challenge.layout_id,
        );
        const track = this.tracks.find((t) => t.id === trackLayout?.track_id);

        if (!track || !trackLayout) {
            return 'Unknown';
        }

        return track.name;
    }

    isChallengeComplete(): boolean {
        return this.getProgressBarValue() === 100;
    }
}
