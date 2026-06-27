import {
    AfterViewInit,
    ChangeDetectorRef,
    Component,
    OnInit,
    ViewChild,
} from '@angular/core';
import { FilterCard } from '../../shared/elements/filter-card/filter-card';
import { Game } from '../../shared/interfaces/Game';
import { Car } from '../../shared/interfaces/Car';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Game as GameService } from '../../shared/services/game';
import { Car as CarService } from '../../shared/services/car';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Setup as SetupService } from '../../shared/services/setup';
import { environment } from '../../../environments/environment';
import { Setup } from '../../shared/interfaces/Setup';

import { MatSort, MatSortModule } from '@angular/material/sort';
import { MatTableDataSource, MatTableModule } from '@angular/material/table';
import { CapitalizePipe } from '../../shared/pipes/capitalize-pipe';
import { MatIconModule } from '@angular/material/icon';
import { MatButtonModule } from '@angular/material/button';
import { RouterLink } from '@angular/router';
import { SetupCard } from '../../shared/elements/setup-card/setup-card';
import { Common } from '../../shared/services/common';

@Component({
    selector: 'app-setups',
    imports: [
        FilterCard,
        MatTableModule,
        MatSortModule,
        CapitalizePipe,
        MatIconModule,
        MatButtonModule,
        RouterLink,
        SetupCard,
    ],
    templateUrl: './setups.html',
    styleUrl: './setups.scss',
})
export class Setups implements AfterViewInit, OnInit {
    @ViewChild(MatSort) sort!: MatSort;

    setups: Setup[] = [];
    games: Game[] = [];
    cars: Car[] = [];
    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];

    favoriteSetups: string[] = [];
    setupsToCompare: Setup[] = [];
    selectedSetup: Setup | null = null;

    selectedGame: string = '';
    selectedCar: string = '';
    selectedTrack: string = '';
    selectedConditions: string = '';

    displayedColumns: string[] = [
        'favorite',
        'name',
        'game',
        'track',
        'car',
        'conditions',
        'status',
    ];

    setupDataSource = new MatTableDataSource(this.setups);

    constructor(
        private commonService: Common,
        private cdr: ChangeDetectorRef,
        private gameService: GameService,
        private carService: CarService,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private setupService: SetupService,
    ) {}

    async ngOnInit(): Promise<void> {
        await this.loadInitialData();
        this.favoriteSetups = this.commonService.getFavoriteSetups();
        this.setupsToCompare = this.commonService.getSetupsToCompare();

        // update table data source
        this.setupDataSource.data = this.setups;
    }

    async loadInitialData(): Promise<void> {
        [this.games, this.cars, this.tracks, this.trackLayouts, this.setups] =
            await Promise.all([
                this.gameService.getAllGames(),
                this.carService.getAllCars(),
                this.trackService.getAllTracks(),
                this.trackLayoutService.getAllTrackLayouts(),
                this.setupService.getAllSetups(),
            ]);
    }

    ngAfterViewInit(): void {
        this.setupDataSource.sort = this.sort;
        this.setupDataSource.sortingDataAccessor = (item, property) => {
            switch (property) {
                case 'favorite':
                    return this.isSetupFavorite(item) ? 0 : 1;
                case 'name':
                    return item[property];
                case 'game':
                    return (
                        this.getGameAbbreviationById(
                            item.game_id,
                        )?.toLowerCase() || ''
                    );
                case 'track':
                    return (
                        this.getTrackAbbreviationById(
                            item.track_id,
                        )?.toLowerCase() || ''
                    );
                case 'car':
                    return (
                        this.getCarName(item.car_id ?? '')?.toLowerCase() || ''
                    );
                case 'conditions':
                    return item[property];
                case 'status':
                    return item['is_synced'] ? 0 : 1;
                default:
                    return '';
            }
        };
    }

    getSetupIdsToCompare(): string[] {
        return this.setupsToCompare.flatMap((s) => s.id);
    }

    isSetupFavorite(setup: Setup): boolean {
        return this.favoriteSetups.includes(setup.id);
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

    getGameNames(): string[] {
        const gamesIds: string[] = this.setups.flatMap((s) => s.game_id);
        return Array.from(
            new Set(
                this.games
                    .filter((g) => gamesIds.includes(g.id))
                    .flatMap((g) => g.name),
            ),
        );
    }

    getTrackNames(): string[] {
        const trackIds: string[] = this.setups.flatMap((s) => s.track_id);
        return Array.from(
            new Set(
                this.tracks
                    .filter((t) => trackIds.includes(t.id))
                    .flatMap((t) => t.name),
            ),
        );
    }

    getCarNames(): string[] {
        const carIds: string[] = this.setups.flatMap((s) =>
            s.car_id ? [s.car_id] : [],
        );
        return Array.from(
            new Set(
                this.cars
                    .filter((c) => carIds.includes(c.id))
                    .flatMap((c) => c.name),
            ),
        );
    }

    getConditionNames(): string[] {
        return Array.from(new Set(this.setups.flatMap((s) => s.conditions)));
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

    getSetupDataSource(): MatTableDataSource<Setup> {
        const selectedGameId: string =
            this.games.find((g) => g.name === this.selectedGame)?.id || '';
        const selectedTrackId: string =
            this.tracks.find((t) => t.name === this.selectedTrack)?.id || '';
        const selectedCarId: string =
            this.cars.find((c) => c.name === this.selectedCar)?.id || '';

        const filteredSetups: Setup[] = this.setups.filter(
            (s) =>
                (!this.selectedGame ||
                    this.selectedGame === 'All' ||
                    s.game_id === selectedGameId) &&
                (!this.selectedTrack ||
                    this.selectedTrack === 'All' ||
                    s.track_id === selectedTrackId) &&
                (!this.selectedCar ||
                    this.selectedCar === 'All' ||
                    s.car_id === selectedCarId) &&
                (!this.selectedConditions ||
                    this.selectedConditions === 'All' ||
                    s.conditions === this.selectedConditions),
        );

        this.setupDataSource.data = filteredSetups;
        return this.setupDataSource;
    }

    selectSetup(setup: Setup): void {
        this.selectedSetup = setup;
    }

    clearSelectedSetup(): void {
        this.selectedSetup = null;
    }

    updateSyncStatus(shouldSyncSetup: boolean): void {
        if (shouldSyncSetup) {
            console.log(
                `Synchronizing setup ${this.selectedSetup?.name} to cloud`,
            );
        } else {
            console.log(
                `Removing setup ${this.selectedSetup?.name} from cloud`,
            );
        }
    }

    updateFavoriteSetups(setupIds: string[]): void {
        this.favoriteSetups = setupIds;
        this.commonService.setFavoriteSetups(this.favoriteSetups);
    }

    updateSetupsToCompare(setups: Setup[]): void {
        if (this.setupsToCompare.length <= 3) {
            this.setupsToCompare = setups;
            this.commonService.setSetupsToCompare(this.setupsToCompare);
        } else {
            this.commonService.openSnackBar(
                'You can only select 3 setups to compare',
            );
        }
    }

    deleteSetup(): void {
        console.log(`Deleting setup ${this.selectedSetup?.name}`);
        this.setups = this.setups.filter(
            (s) => s.id !== this.selectedSetup?.id,
        );
        this.selectedSetup = null;
    }
}
