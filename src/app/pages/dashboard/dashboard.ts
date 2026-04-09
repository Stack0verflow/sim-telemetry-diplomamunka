import { Component, OnInit } from '@angular/core';
import { GetDateSincePipe } from '../../shared/pipes/get-date-since-pipe';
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
import { Setup } from '../../shared/interfaces/Setup';
import { environment } from '../../../environments/environment';
import { Common } from '../../shared/services/common';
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

@Component({
    selector: 'app-dashboard',
    imports: [
        GetDateSincePipe,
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
    userName: string = 'Franz Hermann';
    lastSyncDate: string = new Date(Date.now() - 2 * 60 * 1000).toString();

    installedGames: Game[] = environment.installedGames;
    allGames: Game[] = this.installedGames;
    sessions: Session[] = environment.sessions.sort((a, b) =>
        a.endedAt <= b.endedAt ? 1 : -1,
    );
    cars: Car[] = environment.cars;
    setups: Setup[] = environment.setups;
    tracks: Track[] = environment.tracks;
    trackLayouts: TrackLayout[] = environment.trackLayouts;
    trainingPlans: TrainingPlan[] = environment.trainingPlans;
    trainingWeeks: TrainingWeek[] = environment.trainingWeeks;
    workouts: Workout[] = environment.workouts;

    selectedGameForStats: string = '';
    selectedGameForTraining: string = '';

    constructor(private commonService: Common) {}

    ngOnInit(): void {
        this.selectedGameForStats = this.getFavoriteGame(false);
        this.selectedGameForTraining = this.getFavoriteGame(false);
    }

    getGameAbbreviation(gameId: string = this.sessions[0].gameId): string {
        return (
            this.allGames.find((g) => g.id === gameId)?.abbreviation ||
            'Unknown'
        );
    }

    getTrackNameByLayout(layoutId: string = this.sessions[0].layoutId): string {
        const trackLayout = this.trackLayouts.find((t) => t.id === layoutId);
        const track = this.tracks.find((t) => t.id === trackLayout?.trackId);

        if (!track || !trackLayout) {
            return 'Unknown';
        }
        return track.name;
    }

    getTrackNameBySession(sessionId: string): string {
        const session = this.sessions.find((s) => s.id === sessionId);
        const trackLayout = this.trackLayouts.find(
            (t) => t.id === session?.layoutId,
        );
        const track = this.tracks.find((t) => t.id === trackLayout?.trackId);

        if (!session || !track || !trackLayout) {
            return 'Unknown';
        }
        return track.name;
    }

    getCarNameById(carId: string = this.sessions[0].carId): string {
        return this.cars.find((c) => c.id === carId)?.name || 'Unknown';
    }

    getCarNameBySession(sessionId: string): string {
        const session = this.sessions.find((s) => s.id === sessionId);
        return (
            this.cars.find((c) => c.id === session?.carId)?.name || 'Unknown'
        );
    }

    getSessionTotalLapCount(): number {
        return this.sessions[0].laps.length;
    }

    getSessionType(): string {
        return this.sessions[0].type;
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
        return this.sessions[0].averageTemperature + '°C';
    }

    getTotalLapCount(): number {
        return this.sessions.reduce(
            (sum, session) => sum + session.laps.length,
            0,
        );
    }

    getValidLapCount(): number {
        return this.sessions.reduce((sum, session) => {
            const validLaps = session.laps.filter((l) => l.isValid).length;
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
                const gameId = session.gameId;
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

        return this.allGames.find((g) => g.id === gameId)?.name || 'Unknown';
    }

    getGameNames(): string[] {
        return this.allGames
            .map((g) => g.name)
            .sort((a, b) => (a <= b ? -1 : 1));
    }

    updateSelectedGameForGameStats(selectedGameForStats: string): void {
        this.selectedGameForStats = selectedGameForStats;
    }

    updateSelectedGameForTraining(selectedGameForTraining: string): void {
        this.selectedGameForTraining = selectedGameForTraining;
    }

    getBestLapThisWeek(): Lap {
        const oneWeekAgo = new Date();
        oneWeekAgo.setDate(oneWeekAgo.getDate() - 7);

        const selectedGameId = this.allGames.find(
            (g) => g.name === this.selectedGameForStats,
        )?.id;

        const laps: Lap[] = this.sessions
            .filter(
                (s) =>
                    s.gameId === selectedGameId &&
                    s.endedAt &&
                    new Date(s.endedAt) >= oneWeekAgo,
            )
            .flatMap((s) => s.laps || []);

        return laps.sort((a, b) => a.lapTime - b.lapTime)[0];
    }

    getCurrentSkillScore(): number {
        switch (this.selectedGameForStats) {
            case 'Assetto Corsa Competizione':
                return 1638;
            case 'Le Mans Ultimate':
                return 1499;
            case 'F1 2020':
                return 1000;
        }

        return 0;
    }

    getPreviousSkillScore(): number {
        switch (this.selectedGameForStats) {
            case 'Assetto Corsa Competizione':
                return 1635;
            case 'Le Mans Ultimate':
                return 1498;
            case 'F1 2020':
                return 1000;
        }

        return 0;
    }

    getCurrentConsistency(): number {
        switch (this.selectedGameForStats) {
            case 'Assetto Corsa Competizione':
                return 91;
            case 'Le Mans Ultimate':
                return 92;
            case 'F1 2020':
                return 85;
        }

        return 0;
    }

    getPreviousConsistency(): number {
        switch (this.selectedGameForStats) {
            case 'Assetto Corsa Competizione':
                return 90;
            case 'Le Mans Ultimate':
                return 93;
            case 'F1 2020':
                return 85;
        }

        return 0;
    }

    getCurrentTrainingProgress(): TrainingProgress {
        const selectedGameId = this.allGames.find(
            (g) => g.name === this.selectedGameForTraining,
        )?.id;

        const trainingPlan: TrainingPlan = this.trainingPlans.filter(
            (p) => p.gameId === selectedGameId && p.status === 'in progress',
        )[0];

        const trainingWeek: TrainingWeek = this.trainingWeeks.filter(
            (w) =>
                w.trainingId === trainingPlan?.id && w.status === 'in progress',
        )[0];

        const workouts: Workout[] = this.workouts.filter(
            (w) => w.trainingWeekId === trainingWeek?.id,
        );

        return {
            trainingPlan: trainingPlan,
            trainingWeek: trainingWeek,
            workouts: workouts,
        };
    }
}
