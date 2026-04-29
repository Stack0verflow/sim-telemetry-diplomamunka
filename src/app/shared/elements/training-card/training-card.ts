import { Component, Input } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { WorkoutCard } from '../workout-card/workout-card';
import { TrainingProgress } from '../../interfaces/TrainingProgress';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { Workout } from '../../interfaces/Workout';
import { Track } from '../../interfaces/Track';
import { environment } from '../../../../environments/environment';
import { TrackLayout } from '../../interfaces/TrackLayout';

@Component({
    selector: 'app-training-card',
    imports: [MatIconModule, WorkoutCard, MatProgressBarModule],
    templateUrl: './training-card.html',
    styleUrl: './training-card.scss',
})
export class TrainingCard {
    @Input() trainingProgress!: TrainingProgress;
    @Input() customWorkoutClassList?: string = 'bg-3';

    tracks: Track[] = environment.tracks;
    trackLayouts: TrackLayout[] = environment.trackLayouts;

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
            (l) => l.id === workout?.layoutId,
        );

        return this.tracks.find((t) => t.id === layout?.trackId)?.name || '';
    }
}
