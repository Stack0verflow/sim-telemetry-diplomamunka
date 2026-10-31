import { Component, OnDestroy, OnInit } from '@angular/core';
import { Selector } from '../../shared/elements/selector/selector';
import { Game } from '../../shared/interfaces/Game';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Training as TrainingService } from '../../shared/services/training';
import { MatIconModule } from '@angular/material/icon';
import { Session } from '../../shared/interfaces/Session';
import { Card } from '../../shared/elements/card/card';
import { MatListModule } from '@angular/material/list';
import { CapitalizePipe } from '../../shared/pipes/capitalize-pipe';
import {
    AnalysisFeedback,
    AnalysisFeedbackGroup,
} from '../../shared/interfaces/AnalysisFeedback';
import { TrainingProgress } from '../../shared/interfaces/TrainingProgress';
import { TrainingCard } from '../../shared/elements/training-card/training-card';
import { TrainingPlan } from '../../shared/interfaces/TrainingPlan';
import { TrainingPlanReview } from '../../shared/interfaces/TrainingPlanReview';
import { TrainingWeek } from '../../shared/interfaces/TrainingWeek';
import { Workout } from '../../shared/interfaces/Workout';
import { DailyChallenge } from '../../shared/interfaces/DailyChallenge';
import { ChallengeCard } from '../../shared/elements/challenge-card/challenge-card';
import { User as UserService } from '../../shared/services/user';
import {
    CoachingStyle,
    FeedbackDetail,
    TrainingIntensity,
} from '../../shared/interfaces/User';
import { Car } from '../../shared/interfaces/Car';
import { Car as CarService } from '../../shared/services/car';
import { environment } from '../../../environments/environment';
import { UnlistenFn } from '@tauri-apps/api/event';
import {
    TrainingPlanAiEnhancement,
    TrainingPlanAiStatus,
    TrainingPlanAiWeekEnhancement,
    TrainingPlanAiWorkoutEnhancement,
} from '../../shared/interfaces/TrainingPlanAiEnhancement';

@Component({
    selector: 'app-training',
    imports: [
        Selector,
        MatIconModule,
        Card,
        MatListModule,
        CapitalizePipe,
        TrainingCard,
        ChallengeCard,
    ],
    templateUrl: './training.html',
    styleUrl: './training.scss',
})
export class Training implements OnInit, OnDestroy {
    games: Game[] = [];
    cars: Car[] = [];
    sessions: Session[] = [];
    trainingPlans: TrainingPlan[] = [];
    trainingWeeks: TrainingWeek[] = [];
    workouts: Workout[] = [];
    trainingPlanAiEnhancements: TrainingPlanAiEnhancement[] = [];

    strengthFeedbacks: AnalysisFeedback[] = [];
    weaknessFeedbacks: AnalysisFeedback[] = [];
    tipsFeedbacks: AnalysisFeedback[] = [];
    dailyChallenges: DailyChallenge[] = [];

    selectedGame: string = '';
    selectedCarClass: string = '';
    feedbackRequestId: number = 0;
    feedbackDetailLevel: FeedbackDetail;
    private aiStatusUnlisten: UnlistenFn | null = null;
    private destroyed = false;

    constructor(
        private gameService: GameService,
        private carService: CarService,
        private sessionService: SessionService,
        private trainingService: TrainingService,
        private userService: UserService,
    ) {
        this.feedbackDetailLevel =
            this.userService.getSettings().feedback_detail_level;
    }

    async ngOnInit(): Promise<void> {
        try {
            this.aiStatusUnlisten =
                await this.trainingService.listenToTrainingPlanAiStatusChanges(
                    (event) => {
                        void this.refreshTrainingPlanAiEnhancement(
                            event.training_plan_id,
                        );
                    },
                );
        } catch (error) {
            console.error(
                'Failed to listen for training plan AI status changes:',
                error,
            );
        }
        await this.loadInitialData();
        this.selectedGame = this.getFavoriteGame();
        this.selectedCarClass = this.getPreferredCarClass();
        await this.updateFeedbacks();
    }

    ngOnDestroy(): void {
        this.destroyed = true;
        this.aiStatusUnlisten?.();
        this.aiStatusUnlisten = null;
    }

    async loadInitialData(): Promise<void> {
        [
            this.games,
            this.cars,
            this.sessions,
            this.trainingPlans,
            this.trainingPlanAiEnhancements,
            this.trainingWeeks,
            this.workouts,
            this.dailyChallenges,
        ] = await Promise.all([
            this.gameService.getAllGames(),
            this.carService.getAllCars(),
            this.sessionService.getAllSessions(),
            this.trainingService.getAllTrainingPlans(),
            this.trainingService.getAllTrainingPlanAiEnhancements(),
            this.trainingService.getAllTrainingWeeks(),
            this.trainingService.getAllWorkouts(),
            this.trainingService.getAllDailyChallenges(),
        ]);
    }

    getGameNames(): string[] {
        return this.games.map((g) => g.name).sort((a, b) => (a <= b ? -1 : 1));
    }

    getFavoriteGame(): string {
        const gameCount = this.sessions.reduce(
            (map: Map<string, number>, session) => {
                const gameId = session.game_id;
                if (gameId) {
                    map.set(gameId, (map.get(gameId) || 0) + 1);
                }
                return map;
            },
            new Map<string, number>(),
        );

        if (gameCount.size === 0) {
            return '-';
        }

        const gameId = Array.from(gameCount.entries()).reduce((a, b) =>
            b[1] > a[1] ? b : a,
        )[0];

        return this.games.find((g) => g.id === gameId)?.name || 'Unknown';
    }

    updateSelectedGame(selectedGame: string): void {
        this.selectedGame = selectedGame;
        this.selectedCarClass = this.getPreferredCarClass();
        void this.updateFeedbacks();
    }

    updateSelectedCarClass(selectedCarClass: string): void {
        this.selectedCarClass = selectedCarClass;
        void this.updateFeedbacks();
    }

    getSelectedGameId(): string | undefined {
        return this.games.find((game) => game.name === this.selectedGame)?.id;
    }

    getCarClassOptions(): string[] {
        const abbreviation = this.games.find(
            (game) => game.name === this.selectedGame,
        )?.abbreviation;

        if (!abbreviation) {
            return [];
        }

        const carClasses = environment.carClasses as Record<string, string[]>;
        return carClasses[abbreviation] || [];
    }

    getPreferredCarClass(): string {
        const options = this.getCarClassOptions();
        const selectedGameId = this.getSelectedGameId();

        if (!selectedGameId || options.length === 0) {
            return '-';
        }

        const classesByCarId = new Map(
            this.cars.map((car) => [car.id, car.class]),
        );
        const sessionCounts = new Map(options.map((option) => [option, 0]));

        // count the number of sessions for each car class for the selected game
        for (const session of this.sessions) {
            if (session.game_id !== selectedGameId) {
                continue;
            }

            const carClass = classesByCarId.get(session.car_id);
            if (carClass && sessionCounts.has(carClass)) {
                sessionCounts.set(
                    carClass,
                    (sessionCounts.get(carClass) || 0) + 1,
                );
            }
        }

        // find the car class with the highest session count, or
        // return the first option if all counts are zero
        return options.reduce((preferred, option) =>
            (sessionCounts.get(option) || 0) >
            (sessionCounts.get(preferred) || 0)
                ? option
                : preferred,
        );
    }

    async updateFeedbacks(): Promise<void> {
        const requestId = ++this.feedbackRequestId;
        const selectedGameId = this.getSelectedGameId();

        this.clearFeedbacks();

        if (!selectedGameId || !this.selectedCarClass) {
            return;
        }

        const feedbacks: AnalysisFeedbackGroup =
            await this.trainingService.getOverallFeedbacks(
                selectedGameId,
                this.selectedCarClass,
                this.feedbackDetailLevel,
            );

        // ensure that the feedbacks correspond to the latest request,
        // and only update the feedbacks if the requestId matches the current feedbackRequestId
        if (requestId !== this.feedbackRequestId) {
            return;
        }

        this.strengthFeedbacks = feedbacks.strengths;
        this.weaknessFeedbacks = feedbacks.weaknesses;
        this.tipsFeedbacks = feedbacks.tips;
    }

    clearFeedbacks(): void {
        this.strengthFeedbacks = [];
        this.weaknessFeedbacks = [];
        this.tipsFeedbacks = [];
    }

    getCurrentTrainingProgress(): TrainingProgress | null {
        const selectedGameId = this.getSelectedGameId();

        const trainingPlan = this.trainingPlans.find(
            (p) =>
                p.game_id === selectedGameId &&
                p.car_class === this.selectedCarClass &&
                (p.status === 'not started' || p.status === 'in progress'),
        );

        if (!trainingPlan) {
            return null;
        }

        const planWeeks = this.trainingWeeks
            .filter((w) => w.training_id === trainingPlan?.id)
            .sort((left, right) => left.week_number - right.week_number);

        const currentWeek: TrainingWeek =
            planWeeks.find((w) => w.status === 'in progress') ||
            planWeeks.find((w) => w.status === 'not started')!;

        const workouts: Workout[] = this.workouts
            .filter((w) => w.training_week_id === currentWeek?.id)
            .sort((left, right) => left.order_number - right.order_number);

        return this.overlayTrainingPlanAiEnhancement(
            trainingPlan,
            currentWeek,
            workouts,
        );
    }

    // returns the latest finished training plan review that has not been marked as seen
    // if there's a training plan that is currently active, it will not return any finished plan review
    getFinishedTrainingPlanReview(): TrainingPlanReview | null {
        const selectedGameId = this.getSelectedGameId();

        if (!selectedGameId || !this.selectedCarClass) {
            return null;
        }

        const hasActivePlan = this.trainingPlans.some(
            (p) =>
                p.game_id === selectedGameId &&
                p.car_class === this.selectedCarClass &&
                (p.status === 'not started' || p.status === 'in progress'),
        );

        if (hasActivePlan) {
            return null;
        }

        const latestFinishedPlan = this.trainingPlans
            .filter(
                (p) =>
                    p.game_id === selectedGameId &&
                    p.car_class === this.selectedCarClass &&
                    p.status === 'finished',
            )
            .sort((left, right) => {
                const timeDifference =
                    this.getTrainingPlanEndTime(right) -
                    this.getTrainingPlanEndTime(left);
                return timeDifference || left.id.localeCompare(right.id);
            })[0];

        if (!latestFinishedPlan || latestFinishedPlan.is_result_seen) {
            return null;
        }

        const weeks = this.trainingWeeks
            .filter((w) => w.training_id === latestFinishedPlan.id)
            .sort((left, right) => left.week_number - right.week_number);
        const weekIds = new Set(weeks.map((w) => w.id));
        const workouts = this.workouts
            .filter((w) => weekIds.has(w.training_week_id))
            .sort((left, right) => {
                const leftWeek = weeks.findIndex(
                    (w) => w.id === left.training_week_id,
                );
                const rightWeek = weeks.findIndex(
                    (w) => w.id === right.training_week_id,
                );
                return (
                    leftWeek - rightWeek ||
                    left.order_number - right.order_number
                );
            });

        const settings = this.userService.getSettings();
        const baselineScore = latestFinishedPlan.focus_metric_baseline_score;
        const finalScore = latestFinishedPlan.focus_metric_final_score;
        const scoreDifference =
            baselineScore === null || finalScore === null
                ? null
                : finalScore - baselineScore;

        const enhanced = this.overlayTrainingPlanAiEnhancement(
            latestFinishedPlan,
            weeks[0],
            workouts,
        );

        return {
            plan: enhanced.training_plan,
            weeks: this.overlayTrainingWeeks(latestFinishedPlan.id, weeks),
            workouts: enhanced.workouts,
            score_difference: scoreDifference,
            summary: this.getTrainingPlanReviewSummary(
                latestFinishedPlan.focus_metric_id,
                baselineScore,
                finalScore,
                settings.coaching_style,
            ),
            current_intensity: settings.training_plan_intensity,
            recommended_intensity: this.getRecommendedTrainingIntensity(
                finalScore,
                settings.training_plan_intensity,
            ),
        };
    }

    markTrainingPlanResultSeenLocally(trainingPlanId: string): void {
        this.trainingPlans = this.trainingPlans.map((p) =>
            p.id === trainingPlanId ? { ...p, is_result_seen: true } : p,
        );
    }

    // returns the end time of the training plan as a timestamp
    // if the training plan has not ended, returns the last updated time or the creation time as a fallback
    getTrainingPlanEndTime(trainingPlan: TrainingPlan): number {
        const timestamp = Date.parse(
            trainingPlan.ended_at ||
                trainingPlan.last_updated_at ||
                trainingPlan.created_at,
        );

        return Number.isNaN(timestamp) ? 0 : timestamp;
    }

    // returns a summary text of the training plan review based on the focus metric, scores, and coaching style
    // if the baseline or final score is not available, the summary will indicate that the final score is being processed
    getTrainingPlanReviewSummary(
        focusMetricId: string,
        baselineScore: number | null,
        finalScore: number | null,
        coachingStyle: CoachingStyle,
    ): string {
        const metricTitle = this.getMetricTitle(focusMetricId);

        if (baselineScore === null || finalScore === null) {
            switch (coachingStyle) {
                case 'motivational':
                    return `Great work completing your ${metricTitle} plan. Your final score is being processed, and your next opportunity to build on this result will be ready soon.`;
                case 'analytical':
                    return `The ${metricTitle} plan is complete. Final score processing must finish before the baseline comparison can be calculated.`;
                default:
                    return `Your ${metricTitle} plan is complete. The final score is being processed before the result can be compared with your baseline.`;
            }
        }

        const difference = finalScore - baselineScore;
        const trend =
            difference > 0
                ? `improved by ${difference} points`
                : difference < 0
                  ? `decreased by ${Math.abs(difference)} points`
                  : 'remained unchanged';

        const remainingFocus =
            finalScore <= 60
                ? `${metricTitle} remains a priority area.`
                : finalScore < 80
                  ? `${metricTitle} is developing but still needs consistent practice.`
                  : `${metricTitle} is now a strong area that should be maintained.`;
        const nextAction = this.getMetricPracticeRecommendation(focusMetricId);

        switch (coachingStyle) {
            case 'motivational':
                return `You completed the plan and your score ${trend}. ${remainingFocus} Keep building confidence by ${nextAction}`;
            case 'analytical':
                return `Baseline: ${baselineScore}/100. Final: ${finalScore}/100. Difference: ${difference > 0 ? '+' : ''}${difference}. ${remainingFocus} Continue by ${nextAction}`;
            default:
                return `Your score ${trend}, from ${baselineScore}/100 to ${finalScore}/100. ${remainingFocus} Continue by ${nextAction}`;
        }
    }

    // converts the metric ID to a human-readable title by
    // replacing underscores with spaces and capitalizing the first letter
    getMetricTitle(metricId: string): string {
        const words = metricId.replaceAll('_', ' ');
        return words.charAt(0).toUpperCase() + words.slice(1);
    }

    getMetricPracticeRecommendation(metricId: string): string {
        switch (metricId) {
            case 'steering_smoothness':
                return 'using smooth turn-in inputs and reducing mid-corner corrections.';
            case 'throttle_smoothness':
                return 'applying the throttle progressively and avoiding unnecessary lifts.';
            case 'pace_consistency':
                return 'repeating the same braking, apex, exit and lap-time references.';
            case 'braking_consistency':
                return 'using fixed references and repeating your braking points.';
            case 'racing_line_consistency':
                return 'repeating the same turn-in, apex and exit points.';
            default:
                return `continuing focused practice on ${metricId.replaceAll('_', ' ')}.`;
        }
    }

    // returns the recommended training intensity based on the final score and current intensity
    // if the recommended intensity matches the current intensity, it returns null
    getRecommendedTrainingIntensity(
        finalScore: number | null,
        currentIntensity: TrainingIntensity,
    ): Exclude<TrainingIntensity, 'dev'> | null {
        if (finalScore === null) {
            return null;
        }

        const recommendedIntensity =
            finalScore <= 60 ? 'intense' : finalScore < 80 ? 'medium' : 'light';

        return recommendedIntensity === currentIntensity
            ? null
            : recommendedIntensity;
    }

    async generateTrainingPlan(selectedMetricId: string): Promise<void> {
        const selectedGameId = this.getSelectedGameId();

        if (!selectedGameId || !this.selectedCarClass) {
            return;
        }

        const settings = this.userService.getSettings();

        // add the generated training plan, its weeks and workouts to the existing lists,
        // replacing any existing ones with the same IDs
        try {
            const generatedPlan =
                await this.trainingService.generateTrainingPlan(
                    selectedGameId,
                    this.selectedCarClass,
                    selectedMetricId,
                    settings.coaching_style,
                    settings.training_plan_intensity,
                );

            this.trainingPlans = [
                ...this.trainingPlans.filter(
                    (p) => p.id !== generatedPlan.training_plan.id,
                ),
                generatedPlan.training_plan,
            ];
            this.trainingWeeks = [
                ...this.trainingWeeks.filter(
                    (w) =>
                        !generatedPlan.weeks.some(
                            (generatedWeek) => generatedWeek.id === w.id,
                        ),
                ),
                ...generatedPlan.weeks,
            ];
            this.workouts = [
                ...this.workouts.filter(
                    (w) =>
                        !generatedPlan.workouts.some(
                            (generatedWorkout) => generatedWorkout.id === w.id,
                        ),
                ),
                ...generatedPlan.workouts,
            ];
            void this.refreshTrainingPlanAiEnhancement(
                generatedPlan.training_plan.id,
            );
        } catch (error) {
            console.error('Failed to generate training plan:', error);
        }
    }

    async cancelTrainingPlan(trainingPlanId: string): Promise<void> {
        try {
            await this.trainingService.cancelTrainingPlan(trainingPlanId);

            // on success, reload the training plans and weeks to reflect the cancellation
            [this.trainingPlans, this.trainingWeeks] = await Promise.all([
                this.trainingService.getAllTrainingPlans(),
                this.trainingService.getAllTrainingWeeks(),
            ]);
        } catch (error) {
            console.error('Failed to cancel training plan:', error);
        }
    }

    getTrainingPlanAiStatus(
        trainingPlanId: string | undefined,
    ): TrainingPlanAiStatus | null {
        if (!trainingPlanId) {
            return null;
        }

        return (
            this.trainingPlanAiEnhancements.find(
                (enhancement) =>
                    enhancement.training_plan_id === trainingPlanId,
            )?.status ?? null
        );
    }

    /**
     * Returns the AI enhancement status for the currently displayed training plan.
     */
    getDisplayedTrainingPlanAiStatus(): TrainingPlanAiStatus | null {
        const selectedGameId = this.getSelectedGameId();
        const displayedPlan = this.trainingPlans
            .filter(
                (plan) =>
                    plan.game_id === selectedGameId &&
                    plan.car_class === this.selectedCarClass &&
                    (plan.status === 'not started' ||
                        plan.status === 'in progress' ||
                        (plan.status === 'finished' && !plan.is_result_seen)),
            )
            .sort(
                (left, right) =>
                    this.getTrainingPlanEndTime(right) -
                    this.getTrainingPlanEndTime(left),
            )[0];

        return this.getTrainingPlanAiStatus(displayedPlan?.id);
    }

    private async refreshTrainingPlanAiEnhancement(
        trainingPlanId: string,
    ): Promise<void> {
        try {
            const enhancement =
                await this.trainingService.getTrainingPlanAiEnhancement(
                    trainingPlanId,
                );

            if (this.destroyed) {
                return;
            }

            // replace only the enhancement for the specified training plan
            this.trainingPlanAiEnhancements = [
                ...this.trainingPlanAiEnhancements.filter(
                    (item) => item.training_plan_id !== trainingPlanId,
                ),
                ...(enhancement ? [enhancement] : []),
            ];
        } catch (error) {
            console.error(
                `Failed to refresh AI enhancement for training plan '${trainingPlanId}':`,
                error,
            );
        }
    }

    /** Overlays the AI enhancement data on top of the original training plan data if available. */
    private overlayTrainingPlanAiEnhancement(
        trainingPlan: TrainingPlan,
        currentWeek: TrainingWeek,
        workouts: Workout[],
    ): TrainingProgress {
        const output = this.trainingPlanAiEnhancements.find(
            (item) =>
                item.training_plan_id === trainingPlan.id &&
                item.status === 'completed' &&
                item.output,
        )?.output;

        // if there is no AI enhancement output or no training plan,
        // return the original data
        if (!output || !trainingPlan) {
            return {
                training_plan: trainingPlan,
                training_week: currentWeek,
                workouts,
            };
        }

        const weekEnhancements = new Map(
            output.weeks.map((week) => [week.week_id, week]),
        );
        const workoutEnhancements = new Map(
            output.weeks.flatMap((week) =>
                week.workouts.map(
                    (workout) => [workout.workout_id, workout] as const,
                ),
            ),
        );

        return {
            training_plan: {
                ...trainingPlan,
                name: output.plan_name,
                description: output.plan_description,
            },
            training_week: currentWeek
                ? this.overlayWeek(currentWeek, weekEnhancements)
                : currentWeek,
            workouts: workouts.map((workout) =>
                this.overlayWorkout(workout, workoutEnhancements),
            ),
        };
    }

    private overlayTrainingWeeks(
        trainingPlanId: string,
        weeks: TrainingWeek[],
    ): TrainingWeek[] {
        const output = this.trainingPlanAiEnhancements.find(
            (item) =>
                item.training_plan_id === trainingPlanId &&
                item.status === 'completed' &&
                item.output,
        )?.output;

        if (!output) {
            return weeks;
        }

        const enhancements = new Map(
            output.weeks.map((week) => [week.week_id, week]),
        );
        return weeks.map((week) => this.overlayWeek(week, enhancements));
    }

    /** If there's an enhancement for the week, overlays its data on top of the original week */
    private overlayWeek(
        week: TrainingWeek,
        weekEnhancements: Map<string, TrainingPlanAiWeekEnhancement>,
    ): TrainingWeek {
        const aiWeek = weekEnhancements.get(week.id);
        return aiWeek
            ? {
                  ...week,
                  description: aiWeek.description,
                  ai_objective: aiWeek.objective,
              }
            : week;
    }

    /** If there's an enhancement for the workout, overlays its data on top of the original workout */
    private overlayWorkout(
        workout: Workout,
        workoutEnhancements: Map<string, TrainingPlanAiWorkoutEnhancement>,
    ): Workout {
        const aiWorkout = workoutEnhancements.get(workout.id);
        return aiWorkout
            ? {
                  ...workout,
                  description: aiWorkout.instructions,
                  ai_success_criteria: aiWorkout.success_criteria,
              }
            : workout;
    }
}
