import { Component, Input, OnInit } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { WorkoutCard } from '../workout-card/workout-card';
import { TrainingProgress } from '../../interfaces/TrainingProgress';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { Workout } from '../../interfaces/Workout';
import { Track } from '../../interfaces/Track';
import { environment } from '../../../../environments/environment';
import { TrackLayout } from '../../interfaces/TrackLayout';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';

@Component({
    selector: 'app-training-card',
    imports: [MatIconModule, WorkoutCard, MatProgressBarModule],
    templateUrl: './training-card.html',
    styleUrl: './training-card.scss',
})
export class TrainingCard implements OnInit {
    @Input() trainingProgress!: TrainingProgress;
    @Input() customWorkoutClassList?: string = 'bg-3';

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

    getCompletedWorkoutsCount(): number {
        return this.trainingProgress.workouts.filter(
            (w) => w.status === 'finished',
        ).length;
    }

    getProgressBarValue(): number {
        return (
            (this.getCompletedWorkoutsCount() /
                this.trainingProgress.workouts.length) *
            100
        );
    }

    getNextWorkout(): Workout | null {
        const completedWorkouts = this.getCompletedWorkoutsCount();

        if (completedWorkouts === this.trainingProgress.workouts.length) {
            return null;
        }

        return this.trainingProgress.workouts[completedWorkouts];
    }

    getTrackNameForWorkout(): string {
        const workout = this.getNextWorkout();

        const layout = this.trackLayouts.find(
            (l) => l.id === workout?.layout_id,
        );

        return this.tracks.find((t) => t.id === layout?.track_id)?.name || '';
    }
}
