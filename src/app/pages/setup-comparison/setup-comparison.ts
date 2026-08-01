import { Component, OnInit } from '@angular/core';
import { MatCheckboxModule } from '@angular/material/checkbox';
import { Common } from '../../shared/services/common';
import { Setup } from '../../shared/interfaces/Setup';
import { SetupCard } from '../../shared/elements/setup-card/setup-card';
import { Game } from '../../shared/interfaces/Game';
import { Car } from '../../shared/interfaces/Car';
import { Track } from '../../shared/interfaces/Track';
import { Game as GameService } from '../../shared/services/game';
import { Car as CarService } from '../../shared/services/car';
import { Track as TrackService } from '../../shared/services/track';
import { Setup as SetupService } from '../../shared/services/setup';
import { User as UserService } from '../../shared/services/user';
import { Card } from '../../shared/elements/card/card';
import { Selector } from '../../shared/elements/selector/selector';
import { AccentColor } from '../../shared/interfaces/User';

@Component({
    selector: 'app-setup-comparison',
    imports: [MatCheckboxModule, SetupCard, Card, Selector],
    templateUrl: './setup-comparison.html',
    styleUrl: './setup-comparison.scss',
})
export class SetupComparison implements OnInit {
    games: Game[] = [];
    cars: Car[] = [];
    tracks: Track[] = [];
    setups: Setup[] = [];

    setupsToCompare: Setup[] = [];
    favoriteSetups: string[] = [];

    showDifferencesOnly: boolean = false;
    accentColor: AccentColor;

    constructor(
        private commonService: Common,
        private gameService: GameService,
        private carService: CarService,
        private trackService: TrackService,
        private setupService: SetupService,
        private userService: UserService,
    ) {
        this.accentColor = this.userService.getSettings().accent_color;
    }

    async ngOnInit(): Promise<void> {
        await this.loadInitialData();
        this.favoriteSetups = this.commonService.getFavoriteSetups();
        this.setupsToCompare = this.commonService.getSetupsToCompare();
    }

    async loadInitialData(): Promise<void> {
        [this.games, this.cars, this.tracks, this.setups] = await Promise.all([
            this.gameService.getAllGames(),
            this.carService.getAllCars(),
            this.trackService.getAllTracks(),
            this.setupService.getAllSetups(),
        ]);
    }

    toggleShowDifferencesOnly(): void {
        this.showDifferencesOnly = !this.showDifferencesOnly;
    }

    getGameAbbreviationById(gameId: string) {
        return this.games.find((g) => g.id === gameId)?.abbreviation || '';
    }

    getTrackAbbreviationById(trackId: string) {
        return this.tracks.find((t) => t.id === trackId)?.abbreviation || '';
    }

    getCarName(carName: string) {
        return this.cars.find((c) => c.id === carName)?.name || '';
    }

    updateSetupsToCompare(setups: Setup[]): void {
        if (this.setupsToCompare.length <= 3) {
            this.setupsToCompare = setups;
            this.commonService.setSetupsToCompare(this.setupsToCompare);
        }
    }

    // returns all remaining setups
    getRemainingSetupObjects(): Setup[] {
        const comparedSetupIds: string[] = this.setupsToCompare.flatMap(
            (s) => s.id,
        );
        return this.setups.filter((s) => !comparedSetupIds.includes(s.id));
    }

    // returns all remaining setup options besides the already selected ones
    // all options are in a 'name' - 'game name' - 'track name' - 'conditions' format
    getRemainingSetupOptions(): string[] {
        const remainingSetups: Setup[] = this.getRemainingSetupObjects();

        return remainingSetups.flatMap((s) => {
            const capitalizedConditions: string =
                s.conditions.charAt(0).toUpperCase() + s.conditions.slice(1);
            return `${s.name} - ${this.getGameAbbreviationById(s.game_id)} - ${this.getTrackAbbreviationById(s.track_id)} - ${capitalizedConditions}`;
        });
    }

    addSelectedSetup(setupId: string) {
        const newSetup: Setup | undefined = this.setups.find(
            (s) => s.id === setupId,
        );

        if (newSetup) {
            const newSetups = [...this.setupsToCompare, newSetup];
            this.updateSetupsToCompare(newSetups);
        }
    }
}
