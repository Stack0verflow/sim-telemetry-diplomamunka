import { AfterViewInit, Component, ViewChild } from '@angular/core';
import { FilterCard } from '../../shared/elements/filter-card/filter-card';
import { Game } from '../../shared/interfaces/Game';
import { Car } from '../../shared/interfaces/Car';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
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
export class Setups implements AfterViewInit {
    @ViewChild(MatSort) sort!: MatSort;

    setups: Setup[] = environment.setups;
    games: Game[] = environment.games;
    cars: Car[] = environment.cars;
    tracks: Track[] = environment.tracks;
    trackLayouts: TrackLayout[] = environment.trackLayouts;

    favoriteSetups: string[] = [];
    setupsToCompare: Setup[] = [];
    selectedSetup: Setup | null = null;

    selectedGame: string = '';
    selectedTrack: string = '';
    selectedCar: string = '';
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

    constructor(private commonService: Common) {
        this.favoriteSetups = this.commonService.getFavoriteSetups();
        this.setupsToCompare = this.commonService.getSetupsToCompare();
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
                            item.gameId,
                        )?.toLowerCase() || ''
                    );
                case 'track':
                    return (
                        this.getTrackAbbreviationById(
                            item.trackId,
                        )?.toLowerCase() || ''
                    );
                case 'car':
                    return this.getCarNameById(item.carId)?.toLowerCase() || '';
                case 'conditions':
                    return item[property];
                case 'status':
                    return item['isSynced'] ? 0 : 1;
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

    getCarNameById(carId: string) {
        return this.cars.find((c) => c.id === carId)?.name || '';
    }

    getGameNames(): string[] {
        const gamesIds: string[] = this.setups.flatMap((s) => s.gameId);
        return Array.from(
            new Set(
                this.games
                    .filter((g) => gamesIds.includes(g.id))
                    .flatMap((g) => g.name),
            ),
        );
    }

    getTrackNames(): string[] {
        const trackIds: string[] = this.setups.flatMap((s) => s.trackId);
        return Array.from(
            new Set(
                this.tracks
                    .filter((t) => trackIds.includes(t.id))
                    .flatMap((t) => t.name),
            ),
        );
    }

    getCarNames(): string[] {
        const carIds: string[] = this.setups.flatMap((s) => s.carId);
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
                    s.gameId === selectedGameId) &&
                (!this.selectedTrack ||
                    this.selectedTrack === 'All' ||
                    s.trackId === selectedTrackId) &&
                (!this.selectedCar ||
                    this.selectedCar === 'All' ||
                    s.carId === selectedCarId) &&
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
