import { Component, Input } from '@angular/core';
import { DailyChallenge } from '../../interfaces/DailyChallenge';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { Track } from '../../interfaces/Track';
import { environment } from '../../../../environments/environment';
import { TrackLayout } from '../../interfaces/TrackLayout';

@Component({
    selector: 'app-challenge-card',
    imports: [MatIconModule, MatProgressBarModule],
    templateUrl: './challenge-card.html',
    styleUrl: './challenge-card.scss',
})
export class ChallengeCard {
    @Input() challenge!: DailyChallenge;
    @Input() customClassList?: string = '';

    tracks: Track[] = environment.tracks;
    trackLayouts: TrackLayout[] = environment.trackLayouts;

    getProgressBarValue(returnRounded: boolean = false): number {
        const progressBarValue =
            (this.challenge.currentValue / this.challenge.targetValue) * 100;

        if (returnRounded) {
            return Math.round(progressBarValue);
        }

        return progressBarValue;
    }

    getTrackName(): string {
        const trackLayout = this.trackLayouts.find(
            (t) => t.id === this.challenge.layoutId,
        );
        const track = this.tracks.find((t) => t.id === trackLayout?.trackId);

        if (!track || !trackLayout) {
            return 'Unknown';
        }

        return track.name;
    }

    isChallengeComplete(): boolean {
        return this.getProgressBarValue() === 100;
    }
}
