import { Component } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { Session } from '../../shared/interfaces/Session';
import { environment } from '../../../environments/environment';
import { Game } from '../../shared/interfaces/Game';
import { Car } from '../../shared/interfaces/Car';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { FilterCard } from '../../shared/elements/filter-card/filter-card';
import { SessionCard } from '../../shared/elements/session-card/session-card';

@Component({
    selector: 'app-sessions',
    imports: [MatIconModule, FilterCard, SessionCard],
    templateUrl: './sessions.html',
    styleUrl: './sessions.scss',
})
export class Sessions {
    games: Game[] = environment.games;
    sessions: Session[] = environment.sessions.sort((a, b) =>
        a.endedAt <= b.endedAt ? 1 : -1,
    );
    cars: Car[] = environment.cars;
    tracks: Track[] = environment.tracks;
    trackLayouts: TrackLayout[] = environment.trackLayouts;

    selectedGame: string = '';
    selectedTrack: string = '';
    selectedCar: string = '';
    selectedConditions: string = '';

    getGameNames(): string[] {
        const gamesIds: string[] = this.sessions.flatMap((s) => s.gameId);
        return Array.from(
            new Set(
                this.games
                    .filter((g) => gamesIds.includes(g.id))
                    .flatMap((g) => g.name),
            ),
        );
    }

    getTrackNames(): string[] {
        const layoutIds: string[] = this.sessions.flatMap((s) => s.layoutId);
        const trackIds: string[] = this.trackLayouts
            .filter((l) => layoutIds.includes(l.id))
            .flatMap((l) => l.trackId);
        return Array.from(
            new Set(
                this.tracks
                    .filter((t) => trackIds.includes(t.id))
                    .flatMap((t) => t.name),
            ),
        );
    }

    getCarNames(): string[] {
        return Array.from(new Set(this.cars.flatMap((c) => c.name)));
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
            this.trackLayouts.find((l) => l.trackId === selectedTrackId)?.id ||
            '';
        const selectedCarId: string =
            this.cars.find((c) => c.name === this.selectedCar)?.id || '';
        return this.sessions.filter(
            (s) =>
                (!this.selectedGame ||
                    this.selectedGame === 'All' ||
                    s.gameId === selectedGameId) &&
                (!this.selectedTrack ||
                    this.selectedTrack === 'All' ||
                    s.layoutId === selectedLayoutId) &&
                (!this.selectedCar ||
                    this.selectedCar === 'All' ||
                    s.carId === selectedCarId) &&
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
            this.tracks.find((t) => t.id === layout?.trackId)?.abbreviation ||
            ''
        );
    }

    getCarNameById(carId: string): string {
        return this.cars.find((c) => c.id === carId)?.name || '';
    }
}
