import { Component, OnInit } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { Session } from '../../shared/interfaces/Session';
import { Game } from '../../shared/interfaces/Game';
import { Car } from '../../shared/interfaces/Car';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Game as GameService } from '../../shared/services/game';
import { Car as CarService } from '../../shared/services/car';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Session as SessionService } from '../../shared/services/session';
import { FilterCard } from '../../shared/elements/filter-card/filter-card';
import { SessionCard } from '../../shared/elements/session-card/session-card';

@Component({
    selector: 'app-sessions',
    imports: [MatIconModule, FilterCard, SessionCard],
    templateUrl: './sessions.html',
    styleUrl: './sessions.scss',
})
export class Sessions implements OnInit {
    games: Game[] = [];
    cars: Car[] = [];
    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];
    sessions: Session[] = [];

    selectedGame: string = '';
    selectedCar: string = '';
    selectedTrack: string = '';
    selectedConditions: string = '';

    constructor(
        private gameService: GameService,
        private carService: CarService,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private sessionService: SessionService,
    ) {}

    ngOnInit(): void {
        this.loadInitialData();
    }

    async loadInitialData(): Promise<void> {
        [this.games, this.cars, this.tracks, this.trackLayouts, this.sessions] =
            await Promise.all([
                this.gameService.getAllGames(),
                this.carService.getAllCars(),
                this.trackService.getAllTracks(),
                this.trackLayoutService.getAllTrackLayouts(),
                this.sessionService.getAllSessions(),
            ]);

        this.sessions.sort((a, b) => (a.ended_at < b.ended_at ? 1 : -1));
    }

    getGameNames(): string[] {
        const gamesIds: string[] = this.sessions.flatMap((s) => s.game_id);
        return Array.from(
            new Set(
                this.games
                    .filter((g) => gamesIds.includes(g.id))
                    .flatMap((g) => g.name),
            ),
        );
    }

    getTrackNames(): string[] {
        const layoutIds: string[] = this.sessions.flatMap((s) => s.layout_id);
        const trackIds: string[] = this.trackLayouts
            .filter((l) => layoutIds.includes(l.id))
            .flatMap((l) => l.track_id);
        return Array.from(
            new Set(
                this.tracks
                    .filter((t) => trackIds.includes(t.id))
                    .flatMap((t) => t.name),
            ),
        );
    }

    getCarNames(): string[] {
        const carIds: string[] = this.sessions.flatMap((s) => s.car_id);
        return Array.from(
            new Set(
                this.cars
                    .filter((c) => carIds.includes(c.id))
                    .flatMap((c) => c.name),
            ),
        );
    }

    getConditionNames(): string[] {
        return Array.from(new Set(this.sessions.flatMap((s) => s.conditions)));
    }

    updateSelectedGame(selectedGame: string): void {
        this.selectedGame = selectedGame;
    }

    updateSelectedTrack(selectedTrack: string): void {
        this.selectedTrack = selectedTrack;
    }

    updateSelectedCar(selectedCar: string): void {
        this.selectedCar = selectedCar;
    }

    updateSelectedConditions(selectedConditions: string): void {
        this.selectedConditions = selectedConditions;
    }

    getSessions(): Session[] {
        const selectedGameId: string =
            this.games.find((g) => g.name === this.selectedGame)?.id || '';
        const selectedTrackId: string =
            this.tracks.find((t) => t.name === this.selectedTrack)?.id || '';
        const selectedLayoutId: string =
            this.trackLayouts.find((l) => l.track_id === selectedTrackId)?.id ||
            '';
        const selectedCarId: string =
            this.cars.find((c) => c.name === this.selectedCar)?.id || '';
        return this.sessions.filter(
            (s) =>
                (!this.selectedGame ||
                    this.selectedGame === 'All' ||
                    s.game_id === selectedGameId) &&
                (!this.selectedTrack ||
                    this.selectedTrack === 'All' ||
                    s.layout_id === selectedLayoutId) &&
                (!this.selectedCar ||
                    this.selectedCar === 'All' ||
                    s.car_id === selectedCarId) &&
                (!this.selectedConditions ||
                    this.selectedConditions === 'All' ||
                    s.conditions === this.selectedConditions),
        );
    }

    getGameAbbreviationById(gameId: string): string {
        return this.games.find((g) => g.id === gameId)?.abbreviation || '';
    }

    getTrackAbbreviationByLayoutId(layoutId: string): string {
        const layout = this.trackLayouts.find((l) => l.id === layoutId);
        return (
            this.tracks.find((t) => t.id === layout?.track_id)?.abbreviation ||
            ''
        );
    }

    getCarName(carName: string): string {
        return this.cars.find((c) => c.id === carName)?.name || '';
    }
}
