import { Component, OnInit } from '@angular/core';
import { Selector } from '../../shared/elements/selector/selector';
import { Game } from '../../shared/interfaces/Game';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { environment } from '../../../environments/environment';
import { MatIconModule } from '@angular/material/icon';
import { Session } from '../../shared/interfaces/Session';
import { Card } from '../../shared/elements/card/card';
import { MatListModule } from '@angular/material/list';
import { CapitalizePipe } from '../../shared/pipes/capitalize-pipe';
import {
    AnalysisFeedback,
    AnalysisFeedbackGroup,
} from '../../shared/interfaces/AnalysisFeedback';
import { Common } from '../../shared/services/common';
import { TrainingProgress } from '../../shared/interfaces/TrainingProgress';
import { TrainingCard } from '../../shared/elements/training-card/training-card';
import { TrainingPlan } from '../../shared/interfaces/TrainingPlan';
import { TrainingWeek } from '../../shared/interfaces/TrainingWeek';
import { Workout } from '../../shared/interfaces/Workout';
import { DailyChallenge } from '../../shared/interfaces/DailyChallenge';
import { ChallengeCard } from '../../shared/elements/challenge-card/challenge-card';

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
    sessions: Session[] = [];
    trainingPlans: TrainingPlan[] = environment.trainingPlans;
    trainingWeeks: TrainingWeek[] = environment.trainingWeeks;
    workouts: Workout[] = environment.workouts;

    strengthFeedbacks: AnalysisFeedback[] = [];
    weaknessFeedbacks: AnalysisFeedback[] = [];
    tipsFeedbacks: AnalysisFeedback[] = [];
    dailyChallenges: DailyChallenge[] = [];

    selectedGame: string = '';

    constructor(
        private commonService: Common,
        private gameService: GameService,
        private sessionService: SessionService,
    ) {}

    async ngOnInit(): Promise<void> {
        await this.loadInitialData();
        this.selectedGame = this.getFavoriteGame();
        this.updateFeedbacks();
        this.getDailyChallenges();
    }

    async loadInitialData(): Promise<void> {
        [this.games, this.sessions] = await Promise.all([
            this.gameService.getAllGames(),
            this.sessionService.getAllSessions(),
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
        this.updateFeedbacks();
    }

    updateFeedbacks(): void {
        const feedbacks: AnalysisFeedbackGroup =
            this.commonService.getOverallFeedbacks();

        this.strengthFeedbacks = feedbacks.strengths;
        this.weaknessFeedbacks = feedbacks.weaknesses;
        this.tipsFeedbacks = feedbacks.tips;
    }

    getCurrentTrainingProgress(): TrainingProgress {
        const selectedGameId = this.games.find(
            (g) => g.name === this.selectedGame,
        )?.id;

        const trainingPlan: TrainingPlan = this.trainingPlans.filter(
            (p) => p.game_id === selectedGameId && p.status === 'in progress',
        )[0];

        const trainingWeek: TrainingWeek = this.trainingWeeks.filter(
            (w) =>
                w.training_id === trainingPlan?.id &&
                w.status === 'in progress',
        )[0];

        const workouts: Workout[] = this.workouts.filter(
            (w) => w.training_week_id === trainingWeek?.id,
        );

        return {
            training_plan: trainingPlan,
            training_week: trainingWeek,
            workouts: workouts,
        };
    }

    getDailyChallenges(): void {
        this.dailyChallenges = this.commonService.getDailyChallenges();
    }
}
