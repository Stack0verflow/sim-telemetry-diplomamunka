import { HttpErrorResponse } from '@angular/common/http';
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
import { SessionSynchronization } from '../../shared/services/session-synchronization';
import { Setup as SetupService } from '../../shared/services/setup';
import { SetupSynchronization } from '../../shared/services/setup-synchronization';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { User as UserService } from '../../shared/services/user';
import { DEFAULT_USER_SETTINGS } from '../../shared/interfaces/User';
import { Setups } from './setups';

describe('Setups', () => {
    let commonService: jasmine.SpyObj<Common>;
    let cdr: jasmine.SpyObj<ChangeDetectorRef>;
    let gameService: jasmine.SpyObj<GameService>;
    let carService: jasmine.SpyObj<CarService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let setupService: jasmine.SpyObj<SetupService>;
    let sessionSynchronization: jasmine.SpyObj<SessionSynchronization>;
    let setupSynchronization: jasmine.SpyObj<SetupSynchronization>;
    let userService: jasmine.SpyObj<UserService>;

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
            sessionSynchronization,
            setupSynchronization,
            userService,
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
        sessionSynchronization = jasmine.createSpyObj<SessionSynchronization>(
            'SessionSynchronization',
            ['synchronizeSetupLinks'],
        );
        setupSynchronization = jasmine.createSpyObj<SetupSynchronization>(
            'SetupSynchronization',
            ['synchronizeOne', 'removeRemote'],
        );
        userService = jasmine.createSpyObj<UserService>('User', [
            'getSettings',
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
        sessionSynchronization.synchronizeSetupLinks.and.resolveTo();
        setupSynchronization.synchronizeOne.and.resolveTo([]);
        setupSynchronization.removeRemote.and.resolveTo();
        userService.getSettings.and.returnValue({
            ...DEFAULT_USER_SETTINGS,
            synced_setup_visibility: 'public',
        });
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

    it('synchronizes an excluded setup without optimistic changes and reloads persisted state', async () => {
        const component = createComponent();
        const setup = makeSetup('one', { sync_excluded: true });
        const refreshed = makeSetup('one', {
            is_synced: true,
            sync_excluded: false,
            sync_owner_id: 'user-1',
            server_is_public: true,
        });

        let finishSynchronization!: (sessionIds: string[]) => void;
        setupSynchronization.synchronizeOne.and.returnValue(
            new Promise<string[]>((resolve) => {
                finishSynchronization = resolve;
            }),
        );
        setupService.getAllSetups.and.resolveTo([refreshed]);
        component.setups = [setup];
        component.selectedSetup = setup;

        const action = component.handleCloudAction(setup);

        expect(component.isCloudActionPending(setup.id)).toBeTrue();
        expect(component.selectedSetup).toBe(setup);
        expect(component.selectedSetup.is_synced).toBeFalse();
        expect(component.selectedSetup.sync_excluded).toBeTrue();
        expect(setupSynchronization.synchronizeOne).toHaveBeenCalledOnceWith(
            setup,
            'public',
        );
        expect(setupSynchronization.removeRemote).not.toHaveBeenCalled();
        expect(setupService.getAllSetups).not.toHaveBeenCalled();

        await component.handleCloudAction(setup);
        expect(setupSynchronization.synchronizeOne).toHaveBeenCalledTimes(1);

        finishSynchronization([]);
        await action;

        expect(setupService.getAllSetups).toHaveBeenCalledTimes(1);
        expect(component.setups).toEqual([refreshed]);
        expect(component.setupDataSource.data).toEqual([refreshed]);
        expect(component.selectedSetup).toBe(refreshed);
        expect(component.isCloudActionPending(setup.id)).toBeFalse();
    });

    it('repairs affected sessions after a manual upload in after-session mode', async () => {
        const operationOrder: string[] = [];
        const component = createComponent();
        const setup = makeSetup('one');
        const refreshed = makeSetup('one', { is_synced: true });

        setupSynchronization.synchronizeOne.and.resolveTo([
            'session-a',
            'session-b',
        ]);
        setupService.getAllSetups.and.callFake(async () => {
            operationOrder.push('refresh');
            return [refreshed];
        });
        sessionSynchronization.synchronizeSetupLinks.and.callFake(async () => {
            operationOrder.push('repair');
        });
        userService.getSettings.and.returnValue({
            ...DEFAULT_USER_SETTINGS,
            auto_sync_sessions: true,
            session_sync_mode: 'after_session',
            synced_session_visibility: 'public',
            synced_setup_visibility: 'private',
        });

        await component.handleCloudAction(setup);

        expect(setupSynchronization.synchronizeOne).toHaveBeenCalledOnceWith(
            setup,
            'private',
        );
        expect(
            sessionSynchronization.synchronizeSetupLinks,
        ).toHaveBeenCalledOnceWith(['session-a', 'session-b'], 'public');
        expect(operationOrder).toEqual(['refresh', 'repair']);
        expect(component.selectedSetup).toBeNull();
        expect(component.setups).toEqual([refreshed]);
    });

    it('leaves setup-link repairs pending outside enabled after-session mode', async () => {
        const modes = [
            {
                auto_sync_sessions: true,
                session_sync_mode: 'startup_only' as const,
                affectedSessionIds: ['session-a'],
            },
            {
                auto_sync_sessions: false,
                session_sync_mode: 'after_session' as const,
                affectedSessionIds: ['session-a'],
            },
            {
                auto_sync_sessions: true,
                session_sync_mode: 'after_session' as const,
                affectedSessionIds: [],
            },
        ];

        for (const mode of modes) {
            const component = createComponent();
            const setup = makeSetup('one');

            setupSynchronization.synchronizeOne.and.resolveTo(
                mode.affectedSessionIds,
            );
            setupService.getAllSetups.and.resolveTo([
                makeSetup('one', { is_synced: true }),
            ]);
            userService.getSettings.and.returnValue({
                ...DEFAULT_USER_SETTINGS,
                auto_sync_sessions: mode.auto_sync_sessions,
                session_sync_mode: mode.session_sync_mode,
            });

            await component.handleCloudAction(setup);

            expect(
                sessionSynchronization.synchronizeSetupLinks,
            ).not.toHaveBeenCalled();

            setupSynchronization.synchronizeOne.calls.reset();
            setupService.getAllSetups.calls.reset();
            sessionSynchronization.synchronizeSetupLinks.calls.reset();
        }
    });

    it('does not repair sessions when the manual setup upload fails', async () => {
        const component = createComponent();
        const setup = makeSetup('one');

        setupSynchronization.synchronizeOne.and.rejectWith(
            new Error('Setup upload failed'),
        );
        userService.getSettings.and.returnValue({
            ...DEFAULT_USER_SETTINGS,
            auto_sync_sessions: true,
            session_sync_mode: 'after_session',
        });
        spyOn(console, 'error');

        await component.handleCloudAction(setup);

        expect(
            sessionSynchronization.synchronizeSetupLinks,
        ).not.toHaveBeenCalled();
        expect(setupService.getAllSetups).not.toHaveBeenCalled();
    });

    it('keeps the setup upload successful when immediate session repair fails', async () => {
        const error = new Error('Session repair failed');
        const consoleError = spyOn(console, 'error');
        const component = createComponent();
        const setup = makeSetup('one');
        const refreshed = makeSetup('one', { is_synced: true });

        setupSynchronization.synchronizeOne.and.resolveTo(['session-a']);
        setupService.getAllSetups.and.resolveTo([refreshed]);
        sessionSynchronization.synchronizeSetupLinks.and.rejectWith(error);
        userService.getSettings.and.returnValue({
            ...DEFAULT_USER_SETTINGS,
            auto_sync_sessions: true,
            session_sync_mode: 'after_session',
        });

        await component.handleCloudAction(setup);

        expect(component.setups).toEqual([refreshed]);
        expect(consoleError).toHaveBeenCalledOnceWith(
            'Failed to synchronize sessions after setup upload:',
            jasmine.objectContaining({
                event: 'session_synchronization_failed',
                trigger: 'setup-card',
            }),
        );
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Setup synchronized, but linked session repair failed: Session repair failed',
            'error',
        );
        expect(consoleError).not.toHaveBeenCalledWith(
            'Failed to update setup cloud status:',
            jasmine.anything(),
        );
    });

    it('removes a synchronized setup and reloads its persisted exclusion state', async () => {
        const component = createComponent();
        const setup = makeSetup('one', { is_synced: true });
        const refreshed = makeSetup('one', {
            is_synced: false,
            sync_excluded: true,
        });

        setupSynchronization.removeRemote.and.resolveTo();
        setupService.getAllSetups.and.resolveTo([refreshed]);
        component.setups = [setup];
        component.selectedSetup = setup;

        await component.handleCloudAction(setup);

        expect(setupSynchronization.removeRemote).toHaveBeenCalledOnceWith(
            setup,
        );
        expect(setupSynchronization.synchronizeOne).not.toHaveBeenCalled();
        expect(
            sessionSynchronization.synchronizeSetupLinks,
        ).not.toHaveBeenCalled();
        expect(userService.getSettings).not.toHaveBeenCalled();
        expect(component.selectedSetup).toBe(refreshed);
        expect(component.selectedSetup?.is_synced).toBeFalse();
        expect(component.selectedSetup?.sync_excluded).toBeTrue();
    });

    it('does not replace a different selection when a cloud action finishes', async () => {
        const component = createComponent();
        const setup = makeSetup('one');
        const other = makeSetup('two');
        const refreshed = makeSetup('one', { is_synced: true });

        setupSynchronization.synchronizeOne.and.resolveTo([]);
        setupService.getAllSetups.and.resolveTo([refreshed, other]);
        component.setups = [setup, other];
        component.selectedSetup = setup;

        const action = component.handleCloudAction(setup);
        component.selectedSetup = other;
        await action;

        expect(component.selectedSetup).toBe(other);
        expect(component.setups).toEqual([refreshed, other]);
    });

    it('retains UI state and reports authentication, ownership, HTTP and persistence failures', async () => {
        const consoleError = spyOn(console, 'error');

        const failures: { error: unknown; expectedMessage: string }[] = [
            {
                error: new Error(
                    'An authenticated user is required to synchronize setups',
                ),
                expectedMessage:
                    'An authenticated user is required to synchronize setups',
            },
            {
                error: new Error(
                    'Setup one is synchronized with another account',
                ),
                expectedMessage:
                    'Setup one is synchronized with another account',
            },
            {
                error: new HttpErrorResponse({
                    status: 500,
                    error: {
                        error: {
                            code: 'INTERNAL_ERROR',
                            message: 'Setup API is unavailable',
                        },
                    },
                }),
                expectedMessage: 'Setup API is unavailable',
            },
            {
                error: new HttpErrorResponse({
                    status: 401,
                    error: {
                        error: {
                            code: 'UNAUTHENTICATED',
                            message: 'Authentication required',
                        },
                    },
                }),
                expectedMessage:
                    'Your session has expired. Please log in again.',
            },
            {
                error: new HttpErrorResponse({
                    status: 403,
                    error: {
                        error: {
                            code: 'ORIGIN_NOT_ALLOWED',
                            message: 'Origin not allowed',
                        },
                    },
                }),
                expectedMessage:
                    "Cloud synchronization is blocked by the server configuration because this application's origin is not allowed.",
            },
            {
                error: new HttpErrorResponse({ status: 0 }),
                expectedMessage:
                    'Unable to reach the server. Check your internet connection.',
            },
            {
                error: new Error('Failed to persist setup metadata'),
                expectedMessage: 'Failed to persist setup metadata',
            },
        ];

        for (const failure of failures) {
            const component = createComponent();
            const setup = makeSetup('one');

            setupSynchronization.synchronizeOne.and.rejectWith(failure.error);
            component.setups = [setup];
            component.selectedSetup = setup;

            await component.handleCloudAction(setup);

            expect(component.setups).toEqual([setup]);
            expect(component.selectedSetup).toBe(setup);
            expect(setupService.getAllSetups).not.toHaveBeenCalled();
            expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
                failure.expectedMessage,
                'error',
            );
            expect(consoleError).toHaveBeenCalledOnceWith(
                'Failed to update setup cloud status:',
                jasmine.objectContaining({
                    event: 'setup_synchronization_failed',
                    trigger: 'setup-card',
                }),
            );
            expect(component.isCloudActionPending(setup.id)).toBeFalse();

            setupSynchronization.synchronizeOne.calls.reset();
            commonService.openSnackBar.calls.reset();
            consoleError.calls.reset();
        }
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
