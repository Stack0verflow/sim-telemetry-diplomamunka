import { ChangeDetectorRef } from '@angular/core';
import { MatSort } from '@angular/material/sort';
import { EMPTY } from 'rxjs';

import { Car } from '../../shared/interfaces/Car';
import { Game } from '../../shared/interfaces/Game';
import { Setup } from '../../shared/interfaces/Setup';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Car as CarService } from '../../shared/services/car';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Setup as SetupService } from '../../shared/services/setup';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Setups } from './setups';

describe('Setups', () => {
    let commonService: jasmine.SpyObj<Common>;
    let cdr: jasmine.SpyObj<ChangeDetectorRef>;
    let gameService: jasmine.SpyObj<GameService>;
    let carService: jasmine.SpyObj<CarService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let setupService: jasmine.SpyObj<SetupService>;

    const games: Game[] = [
        {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'GA',
            is_auto_detected: false,
        },
        {
            id: 'game-unused',
            name: 'Unused',
            abbreviation: 'UN',
            is_auto_detected: false,
        },
    ];
    const cars: Car[] = [
        {
            id: 'car-a',
            name: 'Car A',
            class: 'GT3',
        },
        {
            id: 'car-b',
            name: 'Car B',
            class: 'GT4',
        },
        {
            id: 'car-unused',
            name: 'Unused Car',
            class: 'GT3',
        },
    ];
    const tracks: Track[] = [
        {
            id: 'track-a',
            name: 'Track A',
            abbreviation: 'TA',
            is_clockwise: true,
        },
        {
            id: 'track-unused',
            name: 'Unused Track',
            abbreviation: 'UT',
            is_clockwise: false,
        },
    ];
    const layouts: TrackLayout[] = [
        {
            id: 'layout-a',
            track_id: 'track-a',
            name: 'Main',
            length: 4000,
            turns: 10,
        },
    ];

    /**
     * Creates a new `Setup` object with the given parameters.
     * @param id The ID of the setup.
     * @param options Additional properties to override in the setup object.
     * @returns A new `Setup` object with the specified ID and options.
     */
    function makeSetup(id: string, options: Partial<Setup> = {}): Setup {
        return {
            id,
            name: `Setup ${id}`,
            user_id: null,
            game_id: 'game-a',
            track_id: 'track-a',
            car_id: 'car-a',
            conditions: 'dry',
            created_at: '2026-09-01',
            last_updated_at: '2026-09-01',
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            source_path: '',
            values_hash: '',
            values: [],
            ...options,
        };
    }

    /**
     * Creates a new `Setups` component instance.
     * @returns A `Setups` component instance.
     */
    function createComponent(): Setups {
        return new Setups(
            commonService,
            cdr,
            gameService,
            carService,
            trackService,
            trackLayoutService,
            setupService,
        );
    }

    beforeEach(() => {
        commonService = jasmine.createSpyObj<Common>('Common', [
            'getFavoriteSetups',
            'getSetupsToCompare',
            'setFavoriteSetups',
            'setSetupsToCompare',
            'openSnackBar',
        ]);
        cdr = jasmine.createSpyObj<ChangeDetectorRef>('ChangeDetectorRef', [
            'detectChanges',
        ]);
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
        ]);
        carService = jasmine.createSpyObj<CarService>('Car', ['getAllCars']);
        trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        trackLayoutService = jasmine.createSpyObj<TrackLayoutService>(
            'TrackLayout',
            ['getAllTrackLayouts'],
        );
        setupService = jasmine.createSpyObj<SetupService>('Setup', [
            'getAllSetups',
        ]);

        commonService.getFavoriteSetups.and.returnValue(['setup-a']);
        commonService.getSetupsToCompare.and.returnValue([
            makeSetup('setup-a'),
        ]);
        gameService.getAllGames.and.resolveTo(games);
        carService.getAllCars.and.resolveTo(cars);
        trackService.getAllTracks.and.resolveTo(tracks);
        trackLayoutService.getAllTrackLayouts.and.resolveTo(layouts);
        setupService.getAllSetups.and.resolveTo([
            makeSetup('setup-a'),
            makeSetup('setup-b', {
                car_id: 'car-b',
                conditions: 'wet',
                is_synced: true,
            }),
        ]);
    });

    it('loads data, favorites, comparisons and table rows on initialization', async () => {
        const component = createComponent();

        await component.ngOnInit();

        expect(component.games).toBe(games);
        expect(component.cars).toBe(cars);
        expect(component.tracks).toBe(tracks);
        expect(component.trackLayouts).toBe(layouts);
        expect(component.setups.length).toBe(2);
        expect(component.favoriteSetups).toEqual(['setup-a']);
        expect(component.getSetupIdsToCompare()).toEqual(['setup-a']);
        expect(component.setupDataSource.data).toBe(component.setups);
    });

    it('configures table sorting for every displayed column', () => {
        const component = createComponent();
        const favorite = makeSetup('setup-a');
        const other = makeSetup('setup-b', { is_synced: true });
        component.favoriteSetups = [favorite.id];
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.sort = {
            sortChange: EMPTY,
            initialized: EMPTY,
        } as unknown as MatSort;

        component.ngAfterViewInit();
        const accessor = component.setupDataSource.sortingDataAccessor;

        expect(accessor(favorite, 'favorite')).toBe(0);
        expect(accessor(other, 'favorite')).toBe(1);
        expect(accessor(favorite, 'name')).toBe('Setup setup-a');
        expect(accessor(favorite, 'game')).toBe('ga');
        expect(accessor(favorite, 'track')).toBe('ta');
        expect(accessor(favorite, 'car')).toBe('car a');
        expect(accessor(favorite, 'conditions')).toBe('dry');
        expect(accessor(favorite, 'status')).toBe(1);
        expect(accessor(other, 'status')).toBe(0);
        expect(accessor(favorite, 'unknown')).toBe('');
    });

    it('resolves favorite and related entity values with fallbacks', () => {
        const component = createComponent();
        const item = makeSetup('setup-a');
        component.favoriteSetups = [item.id];
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;

        expect(component.isSetupFavorite(item)).toBeTrue();
        expect(component.isSetupFavorite(makeSetup('other'))).toBeFalse();
        expect(component.getGameAbbreviationById('game-a')).toBe('GA');
        expect(component.getGameAbbreviationById('missing')).toBe('');
        expect(component.getTrackAbbreviationById('track-a')).toBe('TA');
        expect(component.getTrackAbbreviationById('missing')).toBe('');
        expect(component.getCarName('car-a')).toBe('Car A');
        expect(component.getCarName('missing')).toBe('');
    });

    it('returns distinct filter options used by available setups', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.setups = [
            makeSetup('one'),
            makeSetup('two'),
            makeSetup('three', { car_id: 'car-b', conditions: 'wet' }),
            makeSetup('without-car', { car_id: undefined }),
        ];

        expect(component.getGameNames()).toEqual(['Game A']);
        expect(component.getTrackNames()).toEqual(['Track A']);
        expect(component.getCarNames()).toEqual(['Car A', 'Car B']);
        expect(component.getConditionNames()).toEqual(['dry', 'wet']);
    });

    it('updates every selected filter and filters the table data', () => {
        const component = createComponent();
        const matching = makeSetup('matching');
        const otherGame = makeSetup('game', { game_id: 'game-unused' });
        const otherTrack = makeSetup('track', { track_id: 'track-unused' });
        const otherCar = makeSetup('car', { car_id: 'car-b' });
        const otherConditions = makeSetup('conditions', { conditions: 'wet' });
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.setups = [
            matching,
            otherGame,
            otherTrack,
            otherCar,
            otherConditions,
        ];

        expect(component.getSetupDataSource().data).toEqual(component.setups);

        component.updateSelectedGame('Game A');
        component.updateSelectedTrack('Track A');
        component.updateSelectedCar('Car A');
        component.updateSelectedConditions('dry');

        expect(component.getSetupDataSource().data).toEqual([matching]);

        component.updateSelectedGame('All');
        component.updateSelectedTrack('All');
        component.updateSelectedCar('All');
        component.updateSelectedConditions('All');

        expect(component.getSetupDataSource().data).toEqual(component.setups);
    });

    it('returns no rows for unknown selected filter values', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.setups = [makeSetup('one')];

        component.selectedGame = 'missing';
        expect(component.getSetupDataSource().data).toEqual([]);

        component.selectedGame = '';
        component.selectedTrack = 'missing';
        expect(component.getSetupDataSource().data).toEqual([]);

        component.selectedTrack = '';
        component.selectedCar = 'missing';
        expect(component.getSetupDataSource().data).toEqual([]);
    });

    it('selects and clears setup details', () => {
        const component = createComponent();
        const item = makeSetup('one');

        component.selectSetup(item);
        expect(component.selectedSetup).toBe(item);

        component.clearSelectedSetup();
        expect(component.selectedSetup).toBeNull();
    });

    it('logs both setup synchronization actions', () => {
        const component = createComponent();
        component.selectedSetup = makeSetup('one');

        const log = spyOn(console, 'log');
        component.updateSyncStatus(true);
        component.updateSyncStatus(false);

        expect(log).toHaveBeenCalledWith(
            'Synchronizing setup Setup one to cloud',
        );
        expect(log).toHaveBeenCalledWith('Removing setup Setup one from cloud');
    });

    it('persists favorite setup ids', () => {
        const component = createComponent();
        const ids = ['one', 'two'];

        component.updateFavoriteSetups(ids);

        expect(component.favoriteSetups).toBe(ids);
        expect(commonService.setFavoriteSetups).toHaveBeenCalledWith(ids);
    });

    it('persists comparison choices within the limit and reports excess choices', () => {
        const component = createComponent();
        const selected = [makeSetup('one'), makeSetup('two')];

        component.updateSetupsToCompare(selected);

        expect(component.setupsToCompare).toBe(selected);
        expect(commonService.setSetupsToCompare).toHaveBeenCalledWith(selected);

        component.setupsToCompare = [
            makeSetup('1'),
            makeSetup('2'),
            makeSetup('3'),
            makeSetup('4'),
        ];
        component.updateSetupsToCompare([makeSetup('replacement')]);

        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'You can only select 3 setups to compare',
        );
    });

    it('deletes the selected setup from local state', () => {
        const component = createComponent();
        const selected = makeSetup('selected');
        const remaining = makeSetup('remaining');
        component.setups = [selected, remaining];
        component.selectedSetup = selected;

        spyOn(console, 'log');
        component.deleteSetup();

        expect(component.setups).toEqual([remaining]);
        expect(component.selectedSetup).toBeNull();
    });
});
