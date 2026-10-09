import { Component, computed, inject, OnInit } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { MatButtonModule } from '@angular/material/button';
import { RouterLink } from '@angular/router';
import { Card } from '../../shared/elements/card/card';
import { GameCard } from '../../shared/elements/game-card/game-card';
import { Game } from '../../shared/interfaces/Game';
import { Session } from '../../shared/interfaces/Session';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Car } from '../../shared/interfaces/Car';
import { AppInitialization } from '../../shared/services/app-initialization';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Car as CarService } from '../../shared/services/car';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Session as SessionService } from '../../shared/services/session';
import { Training as TrainingService } from '../../shared/services/training';
import { User as UserService } from '../../shared/services/user';
import { DataField } from '../../shared/elements/data-field/data-field';
import { DatePipe } from '@angular/common';
import { Selector } from '../../shared/elements/selector/selector';
import { Lap } from '../../shared/interfaces/Lap';
import { LapTimeFormatPipe } from '../../shared/pipes/lap-time-format-pipe';
import { StatCard } from '../../shared/elements/stat-card/stat-card';
import { TrainingPlan } from '../../shared/interfaces/TrainingPlan';
import { TrainingWeek } from '../../shared/interfaces/TrainingWeek';
import { Workout } from '../../shared/interfaces/Workout';
import { TrainingCard } from '../../shared/elements/training-card/training-card';
import { TrainingProgress } from '../../shared/interfaces/TrainingProgress';
import { UnitConversion } from '../../shared/services/unit-conversion';
import { UnitType } from '../../shared/types/UnitConversion';
import { OverallScores } from '../../shared/interfaces/OverallScores';
import { environment } from '../../../environments/environment';
import { Auth } from '../../shared/services/auth';

@Component({
    selector: 'app-dashboard',
    imports: [
        MatIconModule,
        MatButtonModule,
        RouterLink,
        Card,
        GameCard,
        DataField,
        DatePipe,
        Selector,
        LapTimeFormatPipe,
        StatCard,
        TrainingCard,
    ],
    templateUrl: './dashboard.html',
    styleUrl: './dashboard.scss',
})
export class Dashboard implements OnInit {
    private readonly userService = inject(UserService);
    private readonly authService = inject(Auth);

    readonly currentUser = this.authService.currentUser;
    readonly username = computed(
        () =>
            this.currentUser()?.username ?? this.userService.getGuestUsername(),
    );

    games: Game[] = [];
    cars: Car[] = [];
    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];
    sessions: Session[] = [];
    trainingPlans: TrainingPlan[] = [];
    trainingWeeks: TrainingWeek[] = [];
    workouts: Workout[] = [];

    selectedGameForStats: string = '';
    selectedGameForTraining: string = '';
    selectedCarClassForTraining: string = '';
    currentSkillScore: number | null = null;
    previousSkillScore: number | null = null;
    currentConsistencyScore: number | null = null;
    previousConsistencyScore: number | null = null;
    scoresRequestId: number = 0;

    constructor(
        private commonService: Common,
        private gameService: GameService,
        private carService: CarService,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private sessionService: SessionService,
        private trainingService: TrainingService,
        private unitConversionService: UnitConversion,
        private appInitialization: AppInitialization,
    ) {}

    async ngOnInit(): Promise<void> {
        try {
            // wait for the application to finish its startup process before loading the dashboard
            await this.appInitialization.waitForStartup();
            this.appInitialization.setStatus('Loading Dashboard…');

            // load the initial data required for the dashboard
            await this.loadInitialData();
            this.selectedGameForStats = this.getFavoriteGame(false);
            this.selectedGameForTraining = this.getFavoriteGame(false);
            this.selectedCarClassForTraining = this.getPreferredCarClass();

            // update the overall scores based on the loaded data
            await this.updateOverallScores();
        } catch (error) {
            console.error('Failed to initialize Dashboard:', error);
        } finally {
            // mark the application loading as finished
            this.appInitialization.finishLoading();
        }
    }

    async loadInitialData(): Promise<void> {
        [
            this.games,
            this.cars,
            this.tracks,
            this.trackLayouts,
            this.sessions,
            this.trainingPlans,
            this.trainingWeeks,
            this.workouts,
        ] = await Promise.all([
            this.loadDashboardData('games', () =>
                this.gameService.getAllGames(),
            ),
            this.loadDashboardData('cars', () => this.carService.getAllCars()),
            this.loadDashboardData('tracks', () =>
                this.trackService.getAllTracks(),
            ),
            this.loadDashboardData('track layouts', () =>
                this.trackLayoutService.getAllTrackLayouts(),
            ),
            this.loadDashboardData('sessions', () =>
                this.sessionService.getAllSessions(),
            ),
            this.loadDashboardData('training plans', () =>
                this.trainingService.getAllTrainingPlans(),
            ),
            this.loadDashboardData('training weeks', () =>
                this.trainingService.getAllTrainingWeeks(),
            ),
            this.loadDashboardData('workouts', () =>
                this.trainingService.getAllWorkouts(),
            ),
        ]);

        this.sessions.sort((a, b) => (a.ended_at < b.ended_at ? 1 : -1));
    }

    /**
     * Loads the specified dashboard data, handling any errors that occur during the loading process.
     * Loading the data with this method ensures that any errors are caught and logged,
     * preventing the application from crashing.
     * @param dataName The name of the data being loaded.
     * @param load A function that returns a promise resolving to the data array.
     * @returns A promise resolving to the loaded data array, or an empty array if loading fails.
     */
    async loadDashboardData<T>(
        dataName: string,
        load: () => Promise<T[]>,
    ): Promise<T[]> {
        try {
            return await load();
        } catch (error) {
            console.error(`Failed to load Dashboard ${dataName}:`, error);
            return [];
        }
    }

    getInstalledGames(): Game[] {
        return this.games.filter((g) => g.location);
    }

    getGameAbbreviation(gameId: string = this.sessions[0].game_id): string {
        return (
            this.games.find((g) => g.id === gameId)?.abbreviation || 'Unknown'
        );
    }

    getCarName(carId: string = this.sessions[0].car_id): string {
        return this.cars.find((c) => c.id === carId)?.name || 'Unknown';
    }

    getTrackNameByLayout(
        layoutId: string = this.sessions[0].layout_id,
    ): string {
        const trackLayout = this.trackLayouts.find((t) => t.id === layoutId);
        const track = this.tracks.find((t) => t.id === trackLayout?.track_id);

        if (!track || !trackLayout) {
            return 'Unknown';
        }
        return track.name;
    }

    getTrackNameBySession(sessionId: string): string {
        const session = this.sessions.find((s) => s.id === sessionId);
        const trackLayout = this.trackLayouts.find(
            (t) => t.id === session?.layout_id,
        );
        const track = this.tracks.find((t) => t.id === trackLayout?.track_id);

        if (!session || !track || !trackLayout) {
            return 'Unknown';
        }
        return track.name;
    }

    getCarNameBySession(sessionId: string): string {
        const session = this.sessions.find((s) => s.id === sessionId);
        return (
            this.cars.find((c) => c.id === session?.car_id)?.name || 'Unknown'
        );
    }

    getSessionTotalLapCount(): number {
        return this.sessions[0].laps.length;
    }

    getSessionType(): string {
        return this.sessions[0].session_type;
    }

    getSessionLength(): string {
        return this.commonService.formatMsToHoursMinutesAndSeconds(
            this.sessions[0].length,
        );
    }

    getSessionConditions(): string {
        return this.sessions[0].conditions;
    }

    getSessionTemperature(): string {
        const temperature = this.unitConversionService.convert(
            this.sessions[0].average_temperature,
            UnitType.TEMPERATURE,
        );
        return `${temperature.value.toFixed(1)}${temperature.unit}`;
    }

    getTotalLapCount(): number {
        return this.sessions.reduce(
            (sum, session) => sum + session.laps.length,
            0,
        );
    }

    getValidLapCount(): number {
        return this.sessions.reduce((sum, session) => {
            const validLaps = session.laps.filter((l) => l.is_valid).length;
            return sum + validLaps;
        }, 0);
    }

    getTotalGameTime(): string {
        const fullGameTime = this.sessions.reduce(
            (sum, session) => sum + session.length,
            0,
        );
        return this.commonService.formatMsToHoursMinutesAndSeconds(
            fullGameTime,
            false,
        );
    }

    getFavoriteGame(returnGameCount: boolean = true): string {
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

        if (returnGameCount) {
            return `${this.getGameAbbreviation(gameId)} (${gameCount.get(gameId)} Sessions)`;
        }

        return this.games.find((g) => g.id === gameId)?.name || 'Unknown';
    }

    getGameNames(): string[] {
        return this.games.map((g) => g.name).sort((a, b) => (a <= b ? -1 : 1));
    }

    updateSelectedGameForGameStats(selectedGameForStats: string): void {
        this.selectedGameForStats = selectedGameForStats;
        void this.updateOverallScores();
    }

    updateSelectedGameForTraining(selectedGameForTraining: string): void {
        this.selectedGameForTraining = selectedGameForTraining;
        this.selectedCarClassForTraining = this.getPreferredCarClass();
    }

    getBestLapThisWeek(): Lap {
        const oneWeekAgo = new Date();
        oneWeekAgo.setDate(oneWeekAgo.getDate() - 7);

        const selectedGameId = this.games.find(
            (g) => g.name === this.selectedGameForStats,
        )?.id;

        const laps: Lap[] = this.sessions
            .filter(
                (s) =>
                    s.game_id === selectedGameId &&
                    s.ended_at &&
                    new Date(s.ended_at) >= oneWeekAgo,
            )
            .flatMap((s) => s.laps || []);

        return laps.sort((a, b) => a.lap_time - b.lap_time)[0];
    }

    async updateOverallScores(): Promise<void> {
        const requestId = ++this.scoresRequestId;
        const selectedGameId = this.games.find(
            (game) => game.name === this.selectedGameForStats,
        )?.id;

        this.clearOverallScores();

        if (!selectedGameId) {
            return;
        }

        let scores: OverallScores;
        try {
            scores =
                await this.trainingService.getOverallScores(selectedGameId);
        } catch (error) {
            // ensure that the error corresponds to the latest request,
            // and only log the error if the requestId matches the current scoresRequestId
            if (requestId === this.scoresRequestId) {
                console.error('Failed to load overall scores:', error);
            }
            return;
        }

        // ensure that the scores correspond to the latest request,
        // and only update the scores if the requestId matches the current scoresRequestId
        if (requestId !== this.scoresRequestId) {
            return;
        }

        this.currentSkillScore = scores.current_skill_score;
        this.previousSkillScore = scores.previous_skill_score;
        this.currentConsistencyScore = scores.current_consistency_score;
        this.previousConsistencyScore = scores.previous_consistency_score;
    }

    clearOverallScores(): void {
        this.currentSkillScore = null;
        this.previousSkillScore = null;
        this.currentConsistencyScore = null;
        this.previousConsistencyScore = null;
    }

    getCurrentTrainingProgress(): TrainingProgress {
        const selectedGameId = this.getSelectedGameIdForTraining();

        const trainingPlan: TrainingPlan = this.trainingPlans.find(
            (p) =>
                p.game_id === selectedGameId &&
                p.car_class === this.selectedCarClassForTraining &&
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

    updateSelectedCarClass(selectedCarClass: string): void {
        this.selectedCarClassForTraining = selectedCarClass;
    }

    getSelectedGameIdForTraining(): string | undefined {
        return this.games.find((g) => g.name === this.selectedGameForTraining)
            ?.id;
    }

    getCarClassOptions(): string[] {
        const abbreviation = this.games.find(
            (g) => g.name === this.selectedGameForTraining,
        )?.abbreviation;

        if (!abbreviation) {
            return [];
        }

        const carClasses = environment.carClasses as Record<string, string[]>;
        return carClasses[abbreviation] || [];
    }

    getPreferredCarClass(): string {
        const options = this.getCarClassOptions();
        const selectedGameId = this.getSelectedGameIdForTraining();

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
}
