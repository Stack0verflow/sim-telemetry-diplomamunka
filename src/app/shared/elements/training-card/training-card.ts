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
import { TrainingPlanReview } from '../../interfaces/TrainingPlanReview';
import { TrainingPlanAiStatus } from '../../interfaces/TrainingPlanAiEnhancement';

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
    @Input() trainingProgress: TrainingProgress | null = null;
    @Input() finishedPlanReview: TrainingPlanReview | null = null;
    @Input() customWorkoutClassList?: string = 'bg-3';
    @Input() gameId?: string;
    @Input() carClass?: string;
    @Input() showAllWorkouts: boolean = false;
    @Input() showGeneratePlanButton: boolean = false;
    @Input() showCancelButton: boolean = false;
    @Input() aiEnhancementStatus: TrainingPlanAiStatus | null = null;
    @Input() showAiEnhancementStatus: boolean = false;

    @Output() generatePlan = new EventEmitter<string>();
    @Output() cancelPlan = new EventEmitter<string>();
    @Output() trainingPlanResultSeen = new EventEmitter<string>();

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

    // returns the list of workouts for the specified training week
    getReviewWorkoutsForWeek(trainingWeekId: string): Workout[] {
        return (
            this.finishedPlanReview?.workouts.filter(
                (w) => w.training_week_id === trainingWeekId,
            ) || []
        );
    }

    // converts the focus metric ID to a human-readable title by
    // replacing underscores with spaces and capitalizing the first letter
    getReviewMetricTitle(): string {
        const metricId = this.finishedPlanReview?.plan.focus_metric_id || '';
        const words = metricId.replaceAll('_', ' ');
        return words.charAt(0).toUpperCase() + words.slice(1);
    }

    // returns the difference between the final and baseline focus metric scores as a string
    getReviewScoreDifference(): string {
        const difference = this.finishedPlanReview?.score_difference;
        if (difference === null || difference === undefined) {
            return '';
        }

        return difference >= 0 ? `+${difference}` : difference.toString();
    }

    // acknowledges the training plan review and optionally generates the next plan
    async acknowledgeTrainingPlanReview(
        generateNextPlan: boolean,
    ): Promise<void> {
        const trainingPlanId = this.finishedPlanReview?.plan.id;

        if (!trainingPlanId) {
            return;
        }

        try {
            await this.trainingService.markTrainingPlanResultSeen(
                trainingPlanId,
            );
            this.trainingPlanResultSeen.emit(trainingPlanId);

            if (generateNextPlan) {
                await this.createTrainingPlanOptions();
            }
        } catch (error) {
            console.error(
                'Failed to mark training plan result as seen:',
                error,
            );
        }
    }

    getCompletedWorkoutsCount(): number {
        return (this.trainingProgress?.workouts ?? []).filter(
            (w) => w.status === 'finished',
        ).length;
    }

    getProgressBarValue(): number {
        const workoutCount = this.trainingProgress?.workouts.length ?? 0;
        return workoutCount === 0
            ? 0
            : (this.getCompletedWorkoutsCount() / workoutCount) * 100;
    }

    getNextWorkout(): Workout | null {
        if (!this.trainingProgress) {
            return null;
        }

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
        if (this.showCancelButton && this.trainingProgress) {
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

    getAiEnhancementLabel(): string {
        switch (this.aiEnhancementStatus) {
            case 'pending':
                return 'Personalizing…';
            case 'completed':
                return 'AI enhanced';
            default:
                return 'Standard';
        }
    }

    getAiEnhancementTitleText(): string {
        switch (this.aiEnhancementStatus) {
            case 'pending':
                return 'The local LLM is currently personalizing your training plan.';
            case 'completed':
                return 'Your training plan has been enhanced by the local LLM.';
            default:
                return 'This is a standard, not LLM-enhanced training plan.';
        }
    }
}
