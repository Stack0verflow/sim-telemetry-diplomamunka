import { CornerMapEditor } from './corner-map-editor';
import { Common } from '../../shared/services/common';
import { Car as CarService } from '../../shared/services/car';
import { CornerMap } from '../../shared/services/corner-map';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { TrackMap } from '../../shared/services/track-map';
import { ElementRef } from '@angular/core';
import { Car } from '../../shared/interfaces/Car';
import {
    AggregatedCornerMapTelemetry,
    CornerMapRecord,
} from '../../shared/interfaces/CornerMap';
import { Game } from '../../shared/interfaces/Game';
import { Lap } from '../../shared/interfaces/Lap';
import { Session } from '../../shared/interfaces/Session';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { CleanedTelemetry } from '../../shared/interfaces/Telemetry';

describe('CornerMapEditor', () => {
    let commonService: jasmine.SpyObj<Common>;
    let carService: jasmine.SpyObj<CarService>;
    let cornerMapService: jasmine.SpyObj<CornerMap>;
    let gameService: jasmine.SpyObj<GameService>;
    let sessionService: jasmine.SpyObj<SessionService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let trackMapService: jasmine.SpyObj<TrackMap>;

    const game: Game = {
        id: 'game-a',
        name: 'Game A',
        abbreviation: 'GA',
        is_auto_detected: false,
    };
    const car: Car = {
        id: 'car-a',
        name: 'Car A',
        class: 'GT3',
    };
    const track: Track = {
        id: 'track-a',
        name: 'Red Bull Ring',
        abbreviation: 'Red Bull Ring',
        is_clockwise: false,
    };
    const layout: TrackLayout = {
        id: 'layout-a',
        track_id: track.id,
        name: 'Main',
        length: 4318,
        turns: 10,
    };

    /**
     * Creates a `Lap` object with the specified ID, validity and lap time.
     * @param id The ID of the lap.
     * @param isValid Whether the lap is valid.
     * @param lapTime The lap time in milliseconds.
     * @returns A `Lap` object.
     */
    function makeLap(id: string, isValid = true, lapTime = 100000): Lap {
        return {
            id,
            session_id: 'session-a',
            lap_number: 1,
            lap_time: lapTime,
            is_valid: isValid,
        } as Lap;
    }

    /**
     * Creates a `Session` object with the specified ID, laps, car ID, conditions and layout ID.
     * @param id The ID of the session.
     * @param laps An array of Lap objects associated with the session.
     * @param carId The ID of the car used in the session.
     * @param conditions The track conditions during the session.
     * @param layoutId The ID of the track layout used in the session.
     * @returns A `Session` object.
     */
    function makeSession(
        id: string,
        laps: Lap[],
        carId = car.id,
        conditions = 'dry',
        layoutId = layout.id,
    ): Session {
        return {
            id,
            game_id: game.id,
            car_id: carId,
            layout_id: layoutId,
            ended_at: `2026-09-${id === 'newest' ? '12' : '11'}T12:00:00Z`,
            conditions,
            laps,
        } as Session;
    }

    /**
     * Creates an array of `CleanedTelemetry` objects for the specified lap.
     * @param lapId The ID of the lap for which telemetry data is being created.
     * @returns An array of `CleanedTelemetry` objects associated with the specified lap.
     */
    function makeTelemetry(lapId: string): CleanedTelemetry[] {
        return [
            {
                lap_id: lapId,
                lap_type: 'timed',
                timestamp: 0,
                session: { normalized_track_position: 0 },
                physics: { speed: 100, brake: 0, throttle: 1 },
            },
            {
                lap_id: lapId,
                lap_type: 'timed',
                timestamp: 1,
                session: { normalized_track_position: 1 },
                physics: { speed: 120, brake: 1, throttle: 0 },
            },
        ] as CleanedTelemetry[];
    }

    /**
     * Creates an `AggregatedCornerMapTelemetry` object with default values, which can be overridden by the specified properties.
     * @param overrides An object containing properties to override the default values of the aggregated telemetry.
     * @returns An `AggregatedCornerMapTelemetry` object with the specified overrides applied.
     */
    function aggregation(
        overrides: Partial<AggregatedCornerMapTelemetry> = {},
    ): AggregatedCornerMapTelemetry {
        return {
            speedSegments: [],
            brakeSegments: [],
            throttleSegments: [],
            markers: [],
            suggestions: [],
            fastestLapId: null,
            loadedLapCount: 0,
            ...overrides,
        };
    }

    beforeEach(() => {
        commonService = jasmine.createSpyObj<Common>('Common', [
            'loadTrackSVG',
            'openSnackBar',
        ]);
        carService = jasmine.createSpyObj<CarService>('Car', ['getAllCars']);
        cornerMapService = jasmine.createSpyObj<CornerMap>('CornerMap', [
            'loadRecord',
            'importRecord',
            'exportRecord',
            'aggregate',
        ]);
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
        ]);
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
            'loadLapTelemetry',
        ]);
        trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        trackLayoutService = jasmine.createSpyObj<TrackLayoutService>(
            'TrackLayout',
            ['getAllTrackLayouts'],
        );
        trackMapService = jasmine.createSpyObj<TrackMap>('TrackMap', [
            'getLayoutOffset',
            'getSegmentDashArray',
            'getSegmentDashOffset',
            'getTelemetryPosition',
            'getPoint',
        ]);

        commonService.loadTrackSVG.and.resolveTo({
            path: 'M0 0 L1 1',
            transform: '',
        });
        carService.getAllCars.and.resolveTo([car]);
        cornerMapService.loadRecord.and.resolveTo({});
        cornerMapService.importRecord.and.resolveTo(null);
        cornerMapService.exportRecord.and.resolveTo(null);
        cornerMapService.aggregate.and.returnValue(aggregation());
        gameService.getAllGames.and.resolveTo([game]);
        sessionService.getAllSessions.and.resolveTo([]);
        sessionService.loadLapTelemetry.and.resolveTo([]);
        trackService.getAllTracks.and.resolveTo([track]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([layout]);
        trackMapService.getLayoutOffset.and.returnValue(0.36);
        trackMapService.getSegmentDashArray.and.returnValue('10 100');
        trackMapService.getSegmentDashOffset.and.returnValue(-20);
        trackMapService.getTelemetryPosition.and.returnValue(0.5);
        trackMapService.getPoint.and.returnValue({ x: 25, y: 30 });
    });

    /**
     * Creates a `CornerMapEditor` instance with the mocked services.
     * @returns A `CornerMapEditor` instance.
     */
    function createEditor(): CornerMapEditor {
        return new CornerMapEditor(
            commonService,
            carService,
            cornerMapService,
            gameService,
            sessionService,
            trackService,
            trackLayoutService,
            trackMapService,
        );
    }

    it('validates unique, ordered, non-overlapping corners', () => {
        const editor = createEditor();
        editor.corners = [
            { number: 1, name: 'Turn 1', start: 0.1, end: 0.2 },
            { number: 2, name: 'Turn 2', start: 0.3, end: 0.4 },
        ];

        expect(editor.getValidationErrors()).toEqual([]);

        editor.corners[1].number = 1;
        editor.corners[1].start = 0.15;

        expect(editor.getValidationErrors().join(' ')).toContain('duplicated');
        expect(editor.getValidationErrors().join(' ')).toContain('overlaps');
    });

    it('filters sessions to valid timed laps on the selected layout', () => {
        const editor = createEditor();
        editor.selectedTrackLayout = {
            id: 'layout-a',
            track_id: 'track',
            name: 'Main',
            length: 1,
            turns: 1,
        };

        editor.sessions = [
            {
                id: 'usable',
                layout_id: 'layout-a',
                laps: [{ is_valid: true, lap_time: 100 }],
            },
            {
                id: 'invalid',
                layout_id: 'layout-a',
                laps: [{ is_valid: false, lap_time: 100 }],
            },
            {
                id: 'other',
                layout_id: 'layout-b',
                laps: [{ is_valid: true, lap_time: 100 }],
            },
        ] as never;

        expect(editor.getCompatibleSessions().length).toBe(1);
        expect(editor.getCompatibleSessions().map((s) => s.id)).toEqual([
            'usable',
        ]);
    });

    it('loads and sorts the editor data during initialization', async () => {
        const editor = createEditor();
        const olderSession = makeSession('older', []);
        const newestSession = makeSession('newest', []);
        const record: CornerMapRecord = {
            [layout.id]: [{ number: 1, name: 'Turn 1', start: 0.1, end: 0.2 }],
        };

        sessionService.getAllSessions.and.resolveTo([
            olderSession,
            newestSession,
        ]);
        cornerMapService.loadRecord.and.resolveTo(record);

        await editor.ngOnInit();

        expect(editor.games).toEqual([game]);
        expect(editor.cars).toEqual([car]);
        expect(editor.tracks).toEqual([track]);
        expect(editor.trackLayouts).toEqual([layout]);
        expect(editor.sessions.map((session) => session.id)).toEqual([
            'newest',
            'older',
        ]);
        expect(editor.cornerMapRecord).toBe(record);
        expect(editor.loading).toBeFalse();
    });

    it('reports initialization failures and finishes loading', async () => {
        const editor = createEditor();
        gameService.getAllGames.and.rejectWith(new Error('unavailable'));

        await editor.ngOnInit();

        expect(editor.loadError).toBe('Failed to load editor data');
        expect(editor.loading).toBeFalse();
    });

    it('guards navigation when the editor has unsaved changes', () => {
        const editor = createEditor();
        const event = {
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as BeforeUnloadEvent;

        editor.warnBeforeUnload(event);
        expect(event.preventDefault).not.toHaveBeenCalled();
        expect(editor.canDeactivate()).toBeTrue();

        editor.hasUnsavedChanges = true;
        editor.warnBeforeUnload(event);
        expect(event.preventDefault).toHaveBeenCalled();

        const confirm = spyOn(window, 'confirm').and.returnValue(false);
        expect(editor.canDeactivate()).toBeFalse();

        confirm.and.returnValue(true);
        expect(editor.canDeactivate()).toBeTrue();
    });

    it('formats layouts and describes mixed selected sessions', () => {
        const editor = createEditor();
        const secondLayout = {
            id: 'layout-b',
            track_id: 'missing-track',
            name: 'Short',
            length: 1000,
            turns: 3,
        } as TrackLayout;
        const validLap = makeLap('valid');
        editor.tracks = [track];
        editor.trackLayouts = [layout, secondLayout];

        expect(editor.getLayoutNames()).toEqual([
            'Red Bull Ring — Main',
            'Unknown track — Short',
        ]);
        expect(editor.getSelectedLayoutName()).toBeNull();
        expect(editor.getCompatibleSessions()).toEqual([]);

        editor.selectedTrackLayout = layout;
        expect(editor.getSelectedLayoutName()).toBe('Red Bull Ring — Main');

        editor.sessions = [
            makeSession('one', [validLap], 'car-a', 'dry'),
            makeSession('two', [validLap], 'car-b', 'wet'),
        ];
        editor.selectedSessionIds = new Set(['one']);

        expect(
            editor.getSelectedSessions().map((session) => session.id),
        ).toEqual(['one']);
        expect(editor.getMixedSelectionWarning()).toBe('');

        editor.selectedSessionIds.add('two');
        expect(editor.getMixedSelectionWarning()).toContain(
            'different cars and conditions',
        );

        editor.sessions[1] = makeSession('two', [validLap], 'car-b', 'dry');
        expect(editor.getMixedSelectionWarning()).toContain('different cars.');

        editor.sessions[1] = makeSession('two', [validLap], 'car-a', 'wet');
        expect(editor.getMixedSelectionWarning()).toContain(
            'different conditions.',
        );

        editor.sessions[1] = makeSession('two', [validLap]);
        expect(editor.getMixedSelectionWarning()).toBe('');
    });

    it('selects a layout, copies saved corners and loads its newest session', async () => {
        const editor = createEditor();
        const savedCorner = {
            number: 1,
            name: 'Turn 1',
            start: 0.1,
            end: 0.2,
        };
        const newestSession = makeSession('newest', [makeLap('lap')]);
        editor.trackLayouts = [layout];
        editor.sessions = [newestSession];
        editor.cornerMapRecord = { [layout.id]: [savedCorner] };
        editor.telemetryError = 'old error';

        spyOn(editor, 'confirmDiscard').and.returnValue(true);
        spyOn(editor, 'loadTrackLayout').and.resolveTo();
        spyOn(editor, 'loadSelectedTelemetry').and.resolveTo();

        await editor.selectLayout(layout.id);

        expect(editor.selectedTrackLayout).toBe(layout);
        expect(editor.corners).toEqual([savedCorner]);
        expect(editor.corners[0]).not.toBe(savedCorner);
        expect(editor.selectedCornerIndex).toBe(0);
        expect(editor.selectedSessionIds.has(newestSession.id)).toBeTrue();
        expect(editor.telemetryError).toBe('');
        expect(editor.loadTrackLayout).toHaveBeenCalled();
        expect(editor.loadSelectedTelemetry).toHaveBeenCalled();

        await editor.selectLayout(layout.id);
        await editor.selectLayout('missing');

        expect(editor.loadTrackLayout).toHaveBeenCalledTimes(1);
    });

    it('does not change layouts when discarding is declined', async () => {
        const editor = createEditor();
        editor.trackLayouts = [layout];

        spyOn(editor, 'confirmDiscard').and.returnValue(false);
        spyOn(editor, 'loadTrackLayout').and.resolveTo();

        await editor.selectLayout(layout.id);

        expect(editor.selectedTrackLayout).toBeNull();
        expect(editor.loadTrackLayout).not.toHaveBeenCalled();
    });

    it('adds and removes sessions before reloading telemetry', async () => {
        const editor = createEditor();
        const session = makeSession('one', [makeLap('lap')]);

        spyOn(editor, 'loadSelectedTelemetry').and.resolveTo();

        await editor.toggleSession(session, true);
        expect(editor.selectedSessionIds.has(session.id)).toBeTrue();

        await editor.toggleSession(session, false);

        expect(editor.selectedSessionIds.has(session.id)).toBeFalse();
        expect(editor.loadSelectedTelemetry).toHaveBeenCalledTimes(2);
    });

    it('aggregates successful telemetry and reports ignored lap files', async () => {
        const editor = createEditor();
        const goodLap = makeLap('good');
        const badLap = makeLap('bad');
        editor.selectedTrackLayout = layout;
        editor.sessions = [makeSession('one', [goodLap, badLap])];
        editor.selectedSessionIds.add('one');

        sessionService.loadLapTelemetry.and.callFake((lapId) =>
            lapId === badLap.id
                ? Promise.reject(new Error('missing'))
                : Promise.resolve(makeTelemetry(lapId)),
        );

        const result = aggregation({
            loadedLapCount: 1,
            fastestLapId: goodLap.id,
        });
        cornerMapService.aggregate.and.returnValue(result);

        await editor.loadSelectedTelemetry();

        expect(editor.aggregatedTelemetry).toBe(result);
        expect(cornerMapService.aggregate).toHaveBeenCalledWith([
            { lap: goodLap, telemetry: makeTelemetry(goodLap.id) },
        ]);
        expect(editor.telemetryError).toContain(
            '1 lap telemetry file could not be loaded',
        );
        expect(editor.loadingTelemetry).toBeFalse();
    });

    it('handles empty, incomplete and unexpectedly failed telemetry aggregation', async () => {
        const editor = createEditor();
        editor.selectedTrackLayout = layout;
        editor.sessions = [makeSession('one', [])];
        editor.selectedSessionIds.add('one');

        await editor.loadSelectedTelemetry();
        expect(sessionService.loadLapTelemetry).not.toHaveBeenCalled();

        const lap = makeLap('lap');
        editor.sessions = [makeSession('one', [lap])];
        sessionService.loadLapTelemetry.and.resolveTo(makeTelemetry(lap.id));
        cornerMapService.aggregate.and.returnValue(aggregation());

        await editor.loadSelectedTelemetry();
        expect(editor.telemetryError).toContain(
            'No complete timed lap telemetry',
        );

        cornerMapService.aggregate.and.throwError('aggregation failed');
        await editor.loadSelectedTelemetry();

        expect(editor.telemetryError).toBe('Failed to load lap telemetry');
        expect(editor.loadingTelemetry).toBeFalse();
    });

    it('uses generated corner suggestions after confirmation', () => {
        const editor = createEditor();
        const suggestion = {
            number: 2,
            name: 'Turn 2',
            start: 0.3,
            end: 0.4,
            needsReview: true,
        };

        editor.useSuggestions();
        expect(editor.corners).toEqual([]);

        editor.aggregatedTelemetry = aggregation({ suggestions: [suggestion] });
        editor.corners = [{ number: 1, name: 'Turn 1', start: 0.1, end: 0.2 }];
        const confirm = spyOn(window, 'confirm').and.returnValue(false);
        editor.useSuggestions();

        expect(editor.corners[0].number).toBe(1);

        confirm.and.returnValue(true);
        editor.useSuggestions();

        expect(editor.corners).toEqual([suggestion]);
        expect(editor.corners[0]).not.toBe(suggestion);
        expect(editor.selectedCornerIndex).toBe(0);
        expect(editor.hasUnsavedChanges).toBeTrue();
    });

    it('adds, edits, moves, renumbers and deletes corners', () => {
        const editor = createEditor();
        editor.addCorner();

        expect(editor.corners[0]).toEqual({
            number: 1,
            name: 'Turn 1',
            start: 0,
            end: 0.02,
            needsReview: true,
        });

        editor.corners[0].end = 0.99;
        editor.addCorner();

        expect(editor.corners[1].start).toBe(0.98);
        expect(editor.corners[1].end).toBe(1);

        editor.updateCorner(1, 'name', 'Final turn');
        editor.updateCorner(1, 'start', '0.8');

        expect(editor.corners[1].name).toBe('Final turn');
        expect(editor.corners[1].start).toBe(0.8);
        expect(editor.corners[1].needsReview).toBeFalse();

        editor.moveCorner(1, -1);
        expect(editor.selectedCornerIndex).toBe(0);
        expect(editor.corners[0].name).toBe('Final turn');

        editor.moveCorner(0, -1);
        expect(editor.corners[0].name).toBe('Final turn');

        editor.corners[0].name = 'Turn 9';
        editor.renumberCorners();

        expect(editor.corners[0].name).toBe('Turn 1');
        expect(editor.corners[1].number).toBe(2);

        editor.deleteCorner(0);
        expect(editor.corners.length).toBe(1);
        expect(editor.selectedCornerIndex).toBe(0);
        expect(editor.getNextCornerNumber()).toBe(3);
        expect(editor.hasUnsavedChanges).toBeTrue();
    });

    it('resets the selected layout to a copy of its saved corners', () => {
        const editor = createEditor();
        const saved = { number: 1, name: 'Saved', start: 0.2, end: 0.3 };

        spyOn(editor, 'confirmDiscard').and.returnValue(true);
        editor.resetLayout();

        expect(editor.corners).toEqual([]);

        editor.selectedTrackLayout = layout;
        editor.cornerMapRecord = { [layout.id]: [saved] };
        editor.hasUnsavedChanges = true;
        editor.resetLayout();

        expect(editor.corners).toEqual([saved]);
        expect(editor.corners[0]).not.toBe(saved);
        expect(editor.selectedCornerIndex).toBe(0);
        expect(editor.hasUnsavedChanges).toBeFalse();
    });

    it('imports a record and reports import failures', async () => {
        const editor = createEditor();
        const imported: CornerMapRecord = {
            [layout.id]: [
                { number: 1, name: 'Imported', start: 0.1, end: 0.2 },
            ],
        };
        editor.selectedTrackLayout = layout;

        spyOn(editor, 'confirmDiscard').and.returnValue(true);
        cornerMapService.importRecord.and.resolveTo(imported);

        await editor.importRecord();

        expect(editor.cornerMapRecord).toBe(imported);
        expect(editor.corners).toEqual(imported[layout.id]);
        expect(editor.hasUnsavedChanges).toBeFalse();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Corner map record imported',
            'success',
        );

        cornerMapService.importRecord.and.rejectWith('Import denied');

        await editor.importRecord();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Import denied',
            'error',
        );
    });

    it('ignores cancelled and empty record imports', async () => {
        const editor = createEditor();
        const confirm = spyOn(editor, 'confirmDiscard').and.returnValue(false);

        await editor.importRecord();
        expect(cornerMapService.importRecord).not.toHaveBeenCalled();

        confirm.and.returnValue(true);
        await editor.importRecord();

        expect(editor.cornerMapRecord).toEqual({});
        expect(commonService.openSnackBar).not.toHaveBeenCalled();
    });

    it('exports a normalized record and reports export failures', async () => {
        const editor = createEditor();
        editor.selectedTrackLayout = layout;
        editor.cornerMapRecord = {
            other: [{ number: 9, name: 'Other', start: 0, end: 0.1 }],
        };
        editor.corners = [
            {
                number: 1,
                name: '  Turn 1  ',
                start: 0.1,
                end: 0.2,
                needsReview: true,
            },
        ];

        cornerMapService.exportRecord.and.resolveTo('C:/corner-map.json');
        await editor.exportRecord();

        const exported =
            cornerMapService.exportRecord.calls.mostRecent().args[0];

        expect(exported[layout.id]).toEqual([
            { number: 1, name: 'Turn 1', start: 0.1, end: 0.2 },
        ]);
        expect(exported['other']).toEqual(editor.cornerMapRecord['other']);
        expect(editor.cornerMapRecord).toBe(exported);
        expect(editor.hasUnsavedChanges).toBeFalse();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Record exported to C:/corner-map.json',
            'success',
        );

        cornerMapService.exportRecord.and.rejectWith('Export denied');
        await editor.exportRecord();

        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Export denied',
            'error',
        );
    });

    it('does not export without a valid selected layout or destination', async () => {
        const editor = createEditor();
        await editor.exportRecord();

        expect(cornerMapService.exportRecord).not.toHaveBeenCalled();

        editor.selectedTrackLayout = layout;
        editor.corners = [{ number: 0, name: '', start: 1, end: 0 }];
        await editor.exportRecord();

        expect(cornerMapService.exportRecord).not.toHaveBeenCalled();

        editor.corners = [{ number: 1, name: 'Turn 1', start: 0, end: 0.1 }];
        await editor.exportRecord();

        expect(editor.cornerMapRecord).toEqual({});
    });

    it('reports all invalid corner fields and overlap conditions', () => {
        const editor = createEditor();
        editor.corners = [
            { number: 1.5, name: ' ', start: Number.NaN, end: 0.1 },
            { number: 2, name: 'Turn 2', start: 0.5, end: 1.1 },
            { number: 2, name: 'Turn 3', start: 0.4, end: 0.3 },
        ];
        const errors = editor.getValidationErrors().join(' ');

        expect(errors).toContain('positive integer');
        expect(errors).toContain('name is required');
        expect(errors).toContain('boundaries must satisfy');
        expect(errors).toContain('duplicated');
        expect(errors).toContain('overlaps');
    });

    it('formats session labels, speed colors, markers and path segments', () => {
        const editor = createEditor();
        const session = makeSession('one', [makeLap('lap')]);
        editor.games = [game];
        editor.cars = [car];
        editor.aggregatedTelemetry = aggregation({
            speedSegments: [
                { start: 0, end: 0.5, value: 100 },
                { start: 0.5, end: 1, value: 200 },
            ],
        });
        editor.trackPath = new ElementRef({} as SVGPathElement);
        editor.isTrackClockwise = false;
        editor.trackLayoutOffset = 0.25;

        expect(editor.getSessionLabelText(session)).toContain(
            'GA - Car A - dry',
        );
        expect(
            editor.getSessionLabelText(
                makeSession('unknown', [], 'missing-car'),
            ),
        ).toContain('missing-car');
        expect(editor.getSpeedColor({ start: 0, end: 0.5, value: 100 })).toBe(
            'hsl(0, 85%, 50%)',
        );

        editor.aggregatedTelemetry.speedSegments[1].value = 100;

        expect(editor.getSpeedColor({ start: 0, end: 1, value: 100 })).toBe(
            'hsl(60, 85%, 50%)',
        );
        expect(editor.getSegmentDashArray({ start: 0, end: 0.1 })).toBe(
            '10 100',
        );
        expect(editor.getSegmentDashOffset({ start: 0, end: 0.1 })).toBe(-20);
        expect(editor.markerPoint({ kind: 'braking', position: 0.2 })).toEqual({
            x: 25,
            y: 30,
        });

        editor.corners = [{ number: 1, name: 'Turn 1', start: 0.1, end: 0.2 }];

        expect(editor.cornerPoint(0, 'end')).toEqual({ x: 25, y: 30 });
        expect(editor.cornerPoint(99, 'start')).toEqual({ x: 25, y: 30 });
    });

    it('starts, applies and ends a corner-boundary drag', () => {
        const editor = createEditor();
        const setPointerCapture = jasmine.createSpy('setPointerCapture');

        const pointerEvent = {
            pointerId: 7,
            clientX: 50,
            clientY: 0,
            currentTarget: { setPointerCapture },
            preventDefault: jasmine.createSpy('preventDefault'),
        } as unknown as PointerEvent;

        editor.corners = [
            {
                number: 1,
                name: 'Turn 1',
                start: 0.1,
                end: 0.2,
                needsReview: true,
            },
        ];

        editor.beginDrag(pointerEvent, 0, 'start');
        expect(pointerEvent.preventDefault).toHaveBeenCalled();
        expect(setPointerCapture).toHaveBeenCalledWith(7);
        expect(editor.dragState).toEqual({ index: 0, boundary: 'start' });

        editor.PATH_SEARCH_STEPS = 10;
        editor.trackPath = new ElementRef({
            getTotalLength: () => 100,
            getPointAtLength: (length: number) => ({ x: length, y: 0 }),
        } as unknown as SVGPathElement);
        editor.trackSvg = new ElementRef({
            getScreenCTM: () => ({ inverse: () => ({}) }),
            createSVGPoint: () => ({
                x: 0,
                y: 0,
                matrixTransform: () => ({ x: 50, y: 0 }),
            }),
        } as unknown as SVGSVGElement);
        editor.dragBoundary(pointerEvent);

        expect(trackMapService.getTelemetryPosition).toHaveBeenCalledWith(
            0.5,
            true,
            0,
        );
        expect(editor.corners[0].start).toBe(0.5);
        expect(editor.corners[0].needsReview).toBeFalse();
        expect(editor.hasUnsavedChanges).toBeTrue();

        editor.endDrag();
        expect(editor.dragState).toBeNull();
    });

    it('ignores dragging without state, path, SVG, or a transform matrix', () => {
        const editor = createEditor();
        const event = { clientX: 1, clientY: 2 } as PointerEvent;
        editor.dragBoundary(event);

        expect(trackMapService.getTelemetryPosition).not.toHaveBeenCalled();

        editor.dragState = { index: 0, boundary: 'start' };
        editor.trackPath = new ElementRef({} as SVGPathElement);
        editor.trackSvg = new ElementRef({
            getScreenCTM: () => null,
        } as unknown as SVGSVGElement);
        editor.dragBoundary(event);

        expect(trackMapService.getTelemetryPosition).not.toHaveBeenCalled();
    });

    it('loads track geometry and handles missing maps and tracks', async () => {
        const editor = createEditor();
        editor.tracks = [track];
        editor.selectedTrackLayout = layout;

        await editor.loadTrackLayout();

        expect(trackMapService.getLayoutOffset).toHaveBeenCalledWith(
            'red_bull_ring',
        );
        expect(commonService.loadTrackSVG).toHaveBeenCalledWith(
            'red_bull_ring',
            512,
        );
        expect(editor.trackLayoutSVG.path).toBe('M0 0 L1 1');
        expect(editor.isTrackClockwise).toBeFalse();

        commonService.loadTrackSVG.and.rejectWith('not found');
        await editor.loadTrackLayout();

        expect(editor.trackLayoutSVG).toEqual({ path: '', transform: '' });
        expect(editor.telemetryError).toContain('Red Bull Ring');

        editor.tracks = [];
        await editor.loadTrackLayout();

        expect(editor.trackLayoutSVG).toEqual({ path: '', transform: '' });
    });

    it('handles point and general helper fallbacks', () => {
        const editor = createEditor();
        expect(editor.pointAt(0.5)).toEqual({ x: 0, y: 0 });

        editor.trackPath = new ElementRef({} as SVGPathElement);
        expect(editor.pointAt(0.5)).toEqual({ x: 25, y: 30 });
        expect(trackMapService.getPoint).toHaveBeenCalledWith(
            editor.trackPath.nativeElement,
            0.5,
            true,
            0,
        );
        expect(editor.getNextCornerNumber()).toBe(1);

        editor.markDirty();
        spyOn(window, 'confirm').and.returnValue(true);

        expect(editor.confirmDiscard()).toBeTrue();
        expect(editor.createErrorMessage('specific error', 'fallback')).toBe(
            'specific error',
        );
        expect(editor.createErrorMessage(new Error('error'), 'fallback')).toBe(
            'fallback',
        );
        expect(editor.emptyAggregation()).toEqual(aggregation());
    });
});
