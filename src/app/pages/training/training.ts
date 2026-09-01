import { Component, OnInit } from '@angular/core';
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
import { TrainingWeek } from '../../shared/interfaces/TrainingWeek';
import { Workout } from '../../shared/interfaces/Workout';
import { DailyChallenge } from '../../shared/interfaces/DailyChallenge';
import { ChallengeCard } from '../../shared/elements/challenge-card/challenge-card';
import { User as UserService } from '../../shared/services/user';
import { FeedbackDetail } from '../../shared/interfaces/User';
import { Car } from '../../shared/interfaces/Car';
import { Car as CarService } from '../../shared/services/car';
import { environment } from '../../../environments/environment';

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
export class Training implements OnInit {
    games: Game[] = [];
    cars: Car[] = [];
    sessions: Session[] = [];
    trainingPlans: TrainingPlan[] = [];
    trainingWeeks: TrainingWeek[] = [];
    workouts: Workout[] = [];

    strengthFeedbacks: AnalysisFeedback[] = [];
    weaknessFeedbacks: AnalysisFeedback[] = [];
    tipsFeedbacks: AnalysisFeedback[] = [];
    dailyChallenges: DailyChallenge[] = [];

    selectedGame: string = '';
    selectedCarClass: string = '';
    feedbackRequestId: number = 0;
    feedbackDetailLevel: FeedbackDetail;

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
        await this.loadInitialData();
        this.selectedGame = this.getFavoriteGame();
        this.selectedCarClass = this.getPreferredCarClass();
        await this.updateFeedbacks();
    }

    async loadInitialData(): Promise<void> {
        [
            this.games,
            this.cars,
            this.sessions,
            this.trainingPlans,
            this.trainingWeeks,
            this.workouts,
            this.dailyChallenges,
        ] = await Promise.all([
            this.gameService.getAllGames(),
            this.carService.getAllCars(),
            this.sessionService.getAllSessions(),
            this.trainingService.getAllTrainingPlans(),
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
            return '';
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

    getCurrentTrainingProgress(): TrainingProgress {
        const selectedGameId = this.getSelectedGameId();

        const trainingPlan: TrainingPlan = this.trainingPlans.find(
            (p) =>
                p.game_id === selectedGameId &&
                p.car_class === this.selectedCarClass &&
                (p.status === 'not started' || p.status === 'in progress'),
        )!;

        const planWeeks = this.trainingWeeks
            .filter((w) => w.training_id === trainingPlan?.id)
            .sort((left, right) => left.week_number - right.week_number);

        const currentWeek: TrainingWeek =
            planWeeks.find((w) => w.status === 'in progress') ||
            planWeeks.find((w) => w.status === 'not started')!;

        const workouts: Workout[] = this.workouts
            .filter((w) => w.training_week_id === currentWeek?.id)
            .sort((left, right) => left.order_number - right.order_number);

        return {
            training_plan: trainingPlan,
            training_week: currentWeek,
            workouts: workouts,
        };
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
}
