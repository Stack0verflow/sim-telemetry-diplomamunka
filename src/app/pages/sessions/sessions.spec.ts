import { HttpErrorResponse } from '@angular/common/http';
import { MatDialog, MatDialogRef } from '@angular/material/dialog';
import { of } from 'rxjs';
import { ConfirmDialog } from '../../shared/elements/confirm-dialog/confirm-dialog';
import { Car } from '../../shared/interfaces/Car';
import { Game } from '../../shared/interfaces/Game';
import { Session } from '../../shared/interfaces/Session';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { DEFAULT_USER_SETTINGS } from '../../shared/interfaces/User';
import { Car as CarService } from '../../shared/services/car';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { SessionSynchronization } from '../../shared/services/session-synchronization';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { User as UserService } from '../../shared/services/user';
import { Sessions } from './sessions';

describe('Sessions', () => {
    let gameService: jasmine.SpyObj<GameService>;
    let carService: jasmine.SpyObj<CarService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let sessionService: jasmine.SpyObj<SessionService>;
    let sessionSynchronization: jasmine.SpyObj<SessionSynchronization>;
    let userService: jasmine.SpyObj<UserService>;
    let commonService: jasmine.SpyObj<Common>;
    let dialog: jasmine.SpyObj<MatDialog>;
    let dialogRef: jasmine.SpyObj<MatDialogRef<ConfirmDialog>>;
    let setDialogInput: jasmine.Spy;

    const games: Game[] = [
        {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'GA',
            is_auto_detected: false,
        },
        {
            id: 'game-unused',
            name: 'Unused Game',
            abbreviation: 'UG',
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
            is_clockwise: true,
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
        {
            id: 'layout-unused',
            track_id: 'track-unused',
            name: 'Other',
            length: 3000,
            turns: 8,
        },
    ];

    /**
     * Creates a new `Session` object with the specified parameters.
     * @param id The ID of the session.
     * @param carId The ID of the car associated with the session (default is 'car-a').
     * @param conditions The track conditions for the session (default is 'dry').
     * @returns A `Session` object.
     */
    function makeSession(
        id: string,
        carId = 'car-a',
        conditions = 'dry',
    ): Session {
        return {
            id,
            game_id: 'game-a',
            layout_id: 'layout-a',
            car_id: carId,
            conditions,
            started_at:
                id === 'newer'
                    ? '2026-09-13T09:00:00Z'
                    : '2026-09-12T09:00:00Z',
            ended_at:
                id === 'newer'
                    ? '2026-09-13T10:00:00Z'
                    : '2026-09-12T10:00:00Z',
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            last_synced_metadata_hash: null,
            needs_setup_link_refresh: false,
            laps: [],
        } as unknown as Session;
    }

    /**
     * Creates a new `Sessions` component instance.
     * @returns A `Sessions` component instance.
     */
    function createComponent(): Sessions {
        return new Sessions(
            gameService,
            carService,
            trackService,
            trackLayoutService,
            sessionService,
            sessionSynchronization,
            userService,
            commonService,
            dialog,
        );
    }

    beforeEach(() => {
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
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
            'getSessionById',
        ]);
        sessionSynchronization = jasmine.createSpyObj<SessionSynchronization>(
            'SessionSynchronization',
            [
                'synchronizeAll',
                'synchronizeOne',
                'removeRemote',
                'updateVisibility',
            ],
        );
        userService = jasmine.createSpyObj<UserService>('User', [
            'getSettings',
        ]);
        commonService = jasmine.createSpyObj<Common>('Common', [
            'openSnackBar',
        ]);
        dialog = jasmine.createSpyObj<MatDialog>('MatDialog', ['open']);
        dialogRef = jasmine.createSpyObj<MatDialogRef<ConfirmDialog>>(
            'MatDialogRef',
            ['afterClosed'],
        );
        setDialogInput = jasmine.createSpy('setInput');
        Object.defineProperty(dialogRef, 'componentRef', {
            value: { setInput: setDialogInput },
        });

        gameService.getAllGames.and.resolveTo(games);
        carService.getAllCars.and.resolveTo(cars);
        trackService.getAllTracks.and.resolveTo(tracks);
        trackLayoutService.getAllTrackLayouts.and.resolveTo(layouts);
        sessionService.getAllSessions.and.resolveTo([
            makeSession('older'),
            makeSession('newer', 'car-b', 'wet'),
        ]);
        sessionService.getSessionById.and.callFake(async (sessionId) =>
            makeSession(sessionId),
        );
        sessionSynchronization.synchronizeAll.and.resolveTo();
        sessionSynchronization.synchronizeOne.and.resolveTo();
        sessionSynchronization.removeRemote.and.resolveTo();
        sessionSynchronization.updateVisibility.and.resolveTo();
        userService.getSettings.and.returnValue({
            ...DEFAULT_USER_SETTINGS,
            auto_sync_sessions: false,
            session_sync_mode: 'startup_only',
            synced_session_visibility: 'public',
        });
        dialogRef.afterClosed.and.returnValue(of(false));
        dialog.open.and.returnValue(dialogRef);
    });

    it('starts loading on initialization', () => {
        const component = createComponent();

        spyOn(component, 'loadInitialData').and.resolveTo();
        component.ngOnInit();

        expect(component.loadInitialData).toHaveBeenCalled();
    });

    it('loads reference data and sorts sessions newest first', async () => {
        const component = createComponent();
        await component.loadInitialData();

        expect(component.games).toBe(games);
        expect(component.cars).toBe(cars);
        expect(component.tracks).toBe(tracks);
        expect(component.trackLayouts).toBe(layouts);
        expect(component.sessions.map((item) => item.id)).toEqual([
            'newer',
            'older',
        ]);
    });

    it('lists only distinct games, tracks, cars and conditions in sessions', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;
        component.sessions = [
            makeSession('one'),
            makeSession('two'),
            makeSession('three', 'car-b', 'wet'),
        ];

        expect(component.getGameNames()).toEqual(['Game A']);
        expect(component.getTrackNames()).toEqual(['Track A']);
        expect(component.getCarNames()).toEqual(['Car A', 'Car B']);
        expect(component.getConditionNames()).toEqual(['dry', 'wet']);
    });

    it('updates every selected filter', () => {
        const component = createComponent();

        component.updateSelectedGame('Game A');
        component.updateSelectedTrack('Track A');
        component.updateSelectedCar('Car A');
        component.updateSelectedConditions('dry');

        expect(component.selectedGame).toBe('Game A');
        expect(component.selectedTrack).toBe('Track A');
        expect(component.selectedCar).toBe('Car A');
        expect(component.selectedConditions).toBe('dry');
    });

    it('filters sessions by each selected field', () => {
        const component = createComponent();

        const matching = makeSession('matching');
        const otherGame = {
            ...makeSession('other-game'),
            game_id: 'game-unused',
        };
        const otherTrack = {
            ...makeSession('other-track'),
            layout_id: 'layout-unused',
        };
        const otherCar = makeSession('other-car', 'car-b');
        const otherConditions = makeSession('other-conditions', 'car-a', 'wet');

        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;
        component.sessions = [
            matching,
            otherGame,
            otherTrack,
            otherCar,
            otherConditions,
        ];

        expect(component.getSessions()).toEqual(component.sessions);

        component.selectedGame = 'Game A';
        expect(component.getSessions()).not.toContain(otherGame);

        component.selectedTrack = 'Track A';
        expect(component.getSessions()).not.toContain(otherTrack);

        component.selectedCar = 'Car A';
        expect(component.getSessions()).not.toContain(otherCar);

        component.selectedConditions = 'dry';
        expect(component.getSessions()).toEqual([matching]);

        component.selectedGame = 'All';
        component.selectedTrack = 'All';
        component.selectedCar = 'All';
        component.selectedConditions = 'All';

        expect(component.getSessions()).toEqual(component.sessions);
    });

    it('returns no matches for unknown filter values', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;
        component.sessions = [makeSession('one')];

        component.selectedGame = 'Missing Game';
        expect(component.getSessions()).toEqual([]);

        component.selectedGame = '';
        component.selectedTrack = 'Missing Track';
        expect(component.getSessions()).toEqual([]);

        component.selectedTrack = '';
        component.selectedCar = 'Missing Car';
        expect(component.getSessions()).toEqual([]);
    });

    it('resolves related display names and their fallbacks', () => {
        const component = createComponent();
        component.games = games;
        component.cars = cars;
        component.tracks = tracks;
        component.trackLayouts = layouts;

        expect(component.getGameAbbreviationById('game-a')).toBe('GA');
        expect(component.getGameAbbreviationById('missing')).toBe('');
        expect(component.getTrackAbbreviationByLayoutId('layout-a')).toBe('TA');
        expect(component.getTrackAbbreviationByLayoutId('missing')).toBe('');
        expect(component.getCarName('car-a')).toBe('Car A');
        expect(component.getCarName('missing')).toBe('');
    });

    it('synchronizes all sessions independently of automatic settings and reloads the full list', async () => {
        const component = createComponent();
        component.sessions = [makeSession('older')];

        await component.synchronizeAllSessions();

        expect(userService.getSettings).toHaveBeenCalledTimes(1);
        expect(sessionSynchronization.synchronizeAll).toHaveBeenCalledOnceWith(
            'public',
        );
        expect(sessionService.getAllSessions).toHaveBeenCalledTimes(1);
        expect(component.sessions.map((session) => session.id)).toEqual([
            'newer',
            'older',
        ]);
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Sessions synchronized',
            'success',
        );
        expect(component.bulkSynchronizationPending).toBeFalse();
    });

    it('prevents duplicate bulk synchronization and marks every card pending', async () => {
        let resolveSynchronization!: () => void;
        const pendingSynchronization = new Promise<void>((resolve) => {
            resolveSynchronization = resolve;
        });
        sessionSynchronization.synchronizeAll.and.returnValue(
            pendingSynchronization,
        );
        const component = createComponent();
        const session = makeSession('one');
        component.sessions = [session];

        const first = component.synchronizeAllSessions();
        const duplicate = component.synchronizeAllSessions();

        await Promise.resolve();

        expect(component.bulkSynchronizationPending).toBeTrue();
        expect(component.isCloudActionPending(session.id)).toBeTrue();
        expect(sessionSynchronization.synchronizeAll).toHaveBeenCalledTimes(1);

        resolveSynchronization();
        await first;
        await duplicate;

        expect(component.bulkSynchronizationPending).toBeFalse();
    });

    it('uploads one session explicitly and refreshes only its card', async () => {
        const component = createComponent();
        const session = makeSession('one');
        const other = makeSession('other');
        const refreshed = {
            ...session,
            is_synced: true,
            sync_excluded: false,
            server_is_public: true,
        };
        component.sessions = [session, other];
        sessionService.getSessionById.and.resolveTo(refreshed);

        await component.synchronizeSession(session);

        expect(sessionSynchronization.synchronizeOne).toHaveBeenCalledOnceWith(
            session.id,
            'public',
        );
        expect(sessionService.getSessionById).toHaveBeenCalledOnceWith(
            session.id,
        );
        expect(component.sessions).toContain(refreshed);
        expect(component.sessions).toContain(other);
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Session synchronized',
            'success',
        );
        expect(component.isCloudActionPending(session.id)).toBeFalse();
    });

    it('updates visibility and refreshes the affected session', async () => {
        const component = createComponent();
        const session = {
            ...makeSession('one'),
            is_synced: true,
            server_is_public: false,
        };
        const refreshed = { ...session, server_is_public: true };
        component.sessions = [session];
        sessionService.getSessionById.and.resolveTo(refreshed);

        await component.updateSessionVisibility({
            session,
            isPublic: true,
        });

        expect(
            sessionSynchronization.updateVisibility,
        ).toHaveBeenCalledOnceWith(session.id, true);
        expect(component.sessions).toEqual([refreshed]);
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Session is now public',
            'success',
        );
    });

    it('removes a remote session only after confirmation and refreshes its card', async () => {
        const component = createComponent();
        const session = {
            ...makeSession('one'),
            is_synced: true,
            server_is_public: true,
        };
        const refreshed = {
            ...session,
            is_synced: false,
            sync_excluded: true,
            server_is_public: null,
        };
        component.sessions = [session];
        sessionService.getSessionById.and.resolveTo(refreshed);

        await component.confirmRemoteRemoval(session);
        expect(sessionSynchronization.removeRemote).not.toHaveBeenCalled();

        dialogRef.afterClosed.and.returnValue(of(true));
        await component.confirmRemoteRemoval(session);

        expect(dialog.open).toHaveBeenCalledWith(ConfirmDialog, {
            panelClass: 'confirm-dialog-panel',
        });
        expect(setDialogInput).toHaveBeenCalledWith(
            'title',
            'Remove session from server',
        );
        expect(setDialogInput).toHaveBeenCalledWith(
            'cancelButtonTitle',
            'Cancel',
        );
        expect(setDialogInput).toHaveBeenCalledWith(
            'confirmButtonTitle',
            'Remove',
        );
        expect(sessionSynchronization.removeRemote).toHaveBeenCalledOnceWith(
            session.id,
        );
        expect(component.sessions).toEqual([refreshed]);
    });

    it('prevents duplicate card actions while an operation is pending', async () => {
        let resolveSynchronization!: () => void;
        sessionSynchronization.synchronizeOne.and.returnValue(
            new Promise<void>((resolve) => {
                resolveSynchronization = resolve;
            }),
        );
        const component = createComponent();
        const session = makeSession('one');
        component.sessions = [session];

        const first = component.synchronizeSession(session);
        const duplicate = component.synchronizeSession(session);

        await Promise.resolve();

        expect(component.isCloudActionPending(session.id)).toBeTrue();
        expect(sessionSynchronization.synchronizeOne).toHaveBeenCalledTimes(1);

        resolveSynchronization();
        await first;
        await duplicate;

        expect(component.isCloudActionPending(session.id)).toBeFalse();
    });

    it('reports cloud failures without refreshing or retaining pending state', async () => {
        const consoleError = spyOn(console, 'error');
        const error = new Error('Upload failed');
        sessionSynchronization.synchronizeOne.and.rejectWith(error);
        const component = createComponent();
        const session = makeSession('one');
        component.sessions = [session];

        await component.synchronizeSession(session);

        expect(sessionService.getSessionById).not.toHaveBeenCalled();
        expect(component.sessions).toEqual([session]);
        expect(component.isCloudActionPending(session.id)).toBeFalse();
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Upload failed',
            'error',
        );
        expect(consoleError).toHaveBeenCalled();
    });

    it('reports a session mutation 404 as one normalized conflict', async () => {
        const consoleError = spyOn(console, 'error');
        const conflict = new HttpErrorResponse({
            status: 404,
            error: {
                error: {
                    code: 'SESSION_NOT_FOUND',
                    message: 'Session not found',
                },
            },
        });

        sessionSynchronization.synchronizeOne.and.rejectWith(conflict);
        const component = createComponent();
        const session = makeSession('one');
        component.sessions = [session];

        await component.synchronizeSession(session);

        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'The remote session is missing or unavailable to the current account. Refresh and try again.',
            'error',
        );
        expect(consoleError).toHaveBeenCalledOnceWith(
            'Failed to update session cloud status:',
            jasmine.objectContaining({
                kind: 'conflict',
                status: 404,
                code: 'SESSION_NOT_FOUND',
            }),
        );
        expect(sessionService.getSessionById).not.toHaveBeenCalled();
    });

    it('reports a refresh failure separately after a successful cloud action', async () => {
        const consoleError = spyOn(console, 'error');
        const refreshError = new Error('Snapshot unavailable');
        sessionService.getSessionById.and.rejectWith(refreshError);
        const component = createComponent();
        const session = makeSession('one');
        component.sessions = [session];

        await component.synchronizeSession(session);

        expect(sessionSynchronization.synchronizeOne).toHaveBeenCalledTimes(1);
        expect(commonService.openSnackBar).toHaveBeenCalledOnceWith(
            'Cloud action succeeded, but the session view could not be refreshed: Snapshot unavailable',
            'error',
        );
        expect(consoleError).toHaveBeenCalledWith(
            'Session cloud action succeeded, but the local session refresh failed:',
            jasmine.objectContaining({
                event: 'session_refresh_failed',
                trigger: 'session-card-upload',
            }),
        );
        expect(component.isCloudActionPending(session.id)).toBeFalse();
    });
});
