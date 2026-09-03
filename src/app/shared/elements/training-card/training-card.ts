import {
    Component,
    EventEmitter,
    Input,
    OnChanges,
    OnInit,
    Output,
    SimpleChanges,
} from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { WorkoutCard } from '../workout-card/workout-card';
import { TrainingProgress } from '../../interfaces/TrainingProgress';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { MatButtonModule } from '@angular/material/button';
import { Workout } from '../../interfaces/Workout';
import { Track } from '../../interfaces/Track';
import { TrackLayout } from '../../interfaces/TrackLayout';
import { Track as TrackService } from '../../services/track';
import { TrackLayout as TrackLayoutService } from '../../services/track-layout';
import { Training as TrainingService } from '../../services/training';
import { TrainingPlanOption } from '../../interfaces/TrainingPlanOption';
import { MatDialog, MatDialogModule } from '@angular/material/dialog';
import { ConfirmDialog } from '../confirm-dialog/confirm-dialog';

@Component({
    selector: 'app-training-card',
    imports: [
        MatIconModule,
        WorkoutCard,
        MatProgressBarModule,
        MatButtonModule,
        MatDialogModule,
    ],
    templateUrl: './training-card.html',
    styleUrl: './training-card.scss',
})
export class TrainingCard implements OnInit, OnChanges {
    @Input() trainingProgress!: TrainingProgress;
    @Input() customWorkoutClassList?: string = 'bg-3';
    @Input() gameId?: string;
    @Input() carClass?: string;
    @Input() showAllWorkouts: boolean = false;
    @Input() showGeneratePlanButton: boolean = false;
    @Input() showCancelButton: boolean = false;

    @Output() generatePlan = new EventEmitter<string>();
    @Output() cancelPlan = new EventEmitter<string>();

    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];
    weaknessOptions: TrainingPlanOption[] | null = null;
    selectedWeaknessId: string | null = null;
    // this variable is used as a protection against race conditions when loading training plan options
    trainingOptionsRequestId: number = 0;

    constructor(
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private trainingService: TrainingService,
        private dialog: MatDialog,
    ) {}

    ngOnInit(): void {
        this.loadInitialData();
    }

    ngOnChanges(changes: SimpleChanges): void {
        if (changes['gameId'] || changes['carClass']) {
            this.trainingOptionsRequestId++;
            this.weaknessOptions = null;
            this.selectedWeaknessId = null;
        }
    }

    async loadInitialData(): Promise<void> {
        [this.tracks, this.trackLayouts] = await Promise.all([
            this.trackService.getAllTracks(),
            this.trackLayoutService.getAllTrackLayouts(),
        ]);
    }

    async createTrainingPlanOptions(): Promise<void> {
        if (!this.gameId || !this.carClass) {
            return;
        }

        const requestId = ++this.trainingOptionsRequestId;
        this.weaknessOptions = null;
        this.selectedWeaknessId = null;

        try {
            const options = await this.trainingService.getTrainingPlanOptions(
                this.gameId,
                this.carClass,
            );

            // if the requestId is still the same as the current trainingOptionsRequestId,
            // then we can safely update the weaknessOptions
            if (requestId === this.trainingOptionsRequestId) {
                this.weaknessOptions = options;
            }
        } catch (error) {
            if (requestId === this.trainingOptionsRequestId) {
                console.error('Failed to load training plan options:', error);
            }
        }
    }

    selectWeakness(weaknessId: string): void {
        this.selectedWeaknessId = weaknessId;
    }

    confirmTrainingPlan(): void {
        if (this.selectedWeaknessId) {
            this.generatePlan.emit(this.selectedWeaknessId);
        }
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

    cancelTrainingPlan(): void {
        if (this.showCancelButton) {
            this.cancelPlan.emit(this.trainingProgress.training_plan.id);
        }
    }

    openCancelTrainingPlanDialog(): void {
        if (!this.showCancelButton) {
            return;
        }

        const dialogRef = this.dialog.open(ConfirmDialog, {
            panelClass: 'confirm-dialog-panel',
        });

        dialogRef.componentRef?.setInput('title', 'Cancel training plan');
        dialogRef.componentRef?.setInput(
            'description',
            'Are you sure you want to cancel the training plan? This action cannot be reversed later.',
        );

        dialogRef.afterClosed().subscribe((confirmed: boolean | undefined) => {
            if (confirmed) {
                this.cancelTrainingPlan();
            }
        });
    }
}
