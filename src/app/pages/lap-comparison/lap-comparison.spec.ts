import { ElementRef } from '@angular/core';
import { fakeAsync, flushMicrotasks } from '@angular/core/testing';
import { Game } from '../../shared/interfaces/Game';
import { Lap } from '../../shared/interfaces/Lap';
import { Session } from '../../shared/interfaces/Session';
import { CleanedTelemetry } from '../../shared/interfaces/Telemetry';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { DEFAULT_USER_SETTINGS } from '../../shared/interfaces/User';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { TrackMap as TrackMapService } from '../../shared/services/track-map';
import { User as UserService } from '../../shared/services/user';
import { UnitConversion } from '../../shared/services/unit-conversion';
import { UnitType } from '../../shared/types/UnitConversion';
import { LapComparison } from './lap-comparison';

describe('LapComparison', () => {
    let component: LapComparison;
    let commonService: jasmine.SpyObj<Common>;
    let gameService: jasmine.SpyObj<GameService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let sessionService: jasmine.SpyObj<SessionService>;
    let userService: jasmine.SpyObj<UserService>;
    let unitConversionService: jasmine.SpyObj<UnitConversion>;
    let trackMapService: jasmine.SpyObj<TrackMapService>;

    const game: Game = {
        id: 'game-1',
        name: 'Assetto Corsa Competizione',
        abbreviation: 'ACC',
        is_auto_detected: true,
    };
    const track: Track = {
        id: 'track-1',
        name: 'Red Bull Ring',
        abbreviation: 'Red Bull Ring',
        is_clockwise: false,
    };
    const layout: TrackLayout = {
        id: 'layout-1',
        track_id: track.id,
        name: 'Grand Prix',
        length: 4318,
        turns: 10,
    };

    /**
     * Creates a `Lap` object with the specified ID, lap time and lap number.
     * @param id The ID of the lap.
     * @param lapTime The lap time in milliseconds.
     * @param lapNumber The lap number (default is 1).
     * @returns A `Lap` object.
     */
    function makeLap(id: string, lapTime: number, lapNumber = 1): Lap {
        return {
            id,
            session_id: 'session-1',
            lap_number: lapNumber,
            lap_time: lapTime,
            sector1_time: 30000,
            sector2_time: 30000,
            sector3_time: 30000,
            is_valid: true,
            track_conditions: 'dry',
            weather: 'clear',
            air_temperature: 20,
            track_temperature: 30,
            grip_level: 'optimum',
            rubber_level: 1,
            wind_speed: 0,
            wind_direction: 'north',
        };
    }

    /**
     * Creates a `Session` object with the specified parameters.
     * @param id The ID of the session.
     * @param laps The array of Lap objects associated with the session.
     * @param endedAt The end time of the session (default is '2026-09-11T12:34:00').
     * @param layoutId The ID of the track layout (default is the ID of the predefined layout).
     * @returns A `Session` object.
     */
    function makeSession(
        id: string,
        laps: Lap[],
        endedAt = '2026-09-11T12:34:00',
        layoutId = layout.id,
    ): Session {
        return {
            id,
            user_id: null,
            game_id: game.id,
            layout_id: layoutId,
            car_id: 'car-1',
            status: 'completed',
            length: 100000,
            session_type: 'practice',
            is_online: false,
            started_at: '2026-09-11T11:00:00',
            ended_at: endedAt,
            conditions: 'dry',
            average_temperature: 25,
            analysis_status: 'completed',
            analysis_generated_at: null,
            reference_lap_id: null,
            analysis_metrics: [],
            analysis_feedback: [],
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            last_synced_metadata_hash: null,
            needs_setup_link_refresh: false,
            laps,
        };
    }

    /**
     * Creates a `CleanedTelemetry` object with the specified parameters.
     * @param position The normalized track position.
     * @param timestamp The timestamp in milliseconds.
     * @param speed The speed of the vehicle.
     * @param throttle The throttle input.
     * @param brake The brake input.
     * @param gear The current gear (default is 3).
     * @param rpm The engine RPM (default is 6000).
     * @returns A `CleanedTelemetry` object.
     */
    function makeTelemetry(
        position: number,
        timestamp: number,
        speed: number,
        throttle: number,
        brake: number,
        gear: number | null = 3,
        rpm: number | null = 6000,
    ): CleanedTelemetry {
        return {
            timestamp,
            session_id: 'session-1',
            lap_id: 'lap-1',
            lap_type: 'timed',
            session: { normalized_track_position: position },
            physics: { speed, throttle, brake, gear, rpm },
            static_info: {},
        } as CleanedTelemetry;
    }

    const telemetryA = [
        makeTelemetry(0, 0, 100, 0, 0, 0, 4000),
        makeTelemetry(0.25, 25000, 140, 1.2, 0.1, 3, 6000),
        makeTelemetry(0.75, 70000, 180, 0.6, 1.1, 5, 8000),
        makeTelemetry(1, 100000, 120, 0.2, -0.1, 2, 5000),
    ];
    const telemetryB = [
        makeTelemetry(0, 0, 95, 0.1, 0.2, 1, 3800),
        makeTelemetry(0.25, 30000, 130, 0.8, 0.3, 2, 5500),
        makeTelemetry(0.75, 80000, 170, 0.4, 0.9, 4, 7500),
        makeTelemetry(1, 105000, 110, 0, 0, 2, 4800),
    ];

    beforeEach(() => {
        commonService = jasmine.createSpyObj<Common>('Common', [
            'formatMillisecondsToLapTime',
            'loadTrackSVG',
        ]);
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
        ]);
        trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        trackLayoutService = jasmine.createSpyObj<TrackLayoutService>(
            'TrackLayout',
            ['getAllTrackLayouts'],
        );
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
            'loadLapTelemetry',
        ]);
        userService = jasmine.createSpyObj<UserService>('User', [
            'getSettings',
        ]);
        unitConversionService = jasmine.createSpyObj<UnitConversion>(
            'UnitConversion',
            ['convert'],
        );
        trackMapService = jasmine.createSpyObj<TrackMapService>('TrackMap', [
            'getLayoutOffset',
            'getSegmentDashArray',
            'getSegmentDashOffset',
            'normalizePosition',
        ]);

        commonService.formatMillisecondsToLapTime.and.callFake(
            (value) => `formatted-${Math.round(value)}`,
        );
        commonService.loadTrackSVG.and.resolveTo({
            path: 'M0 0 L1 1',
            transform: '',
        });
        gameService.getAllGames.and.resolveTo([]);
        trackService.getAllTracks.and.resolveTo([]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([]);
        sessionService.getAllSessions.and.resolveTo([]);
        sessionService.loadLapTelemetry.and.resolveTo(telemetryA);
        userService.getSettings.and.returnValue({ ...DEFAULT_USER_SETTINGS });
        unitConversionService.convert.and.callFake((value, unitType) => ({
            value: unitType === UnitType.SPEED ? value * 2 : value,
            unit: unitType === UnitType.SPEED ? 'km/h' : '',
        }));
        trackMapService.getLayoutOffset.and.returnValue(0.25);
        trackMapService.getSegmentDashArray.and.returnValue('10 100');
        trackMapService.getSegmentDashOffset.and.returnValue(-25);
        trackMapService.normalizePosition.and.callFake(
            (position) => ((position % 1) + 1) % 1,
        );

        component = new LapComparison(
            commonService,
            gameService,
            trackService,
            trackLayoutService,
            sessionService,
            userService,
            unitConversionService,
            trackMapService,
        );
    });

    it('loads and sorts all initial selector data', async () => {
        const older = makeSession('older', [], '2026-09-10T12:00:00');
        const newer = makeSession('newer', [], '2026-09-11T12:00:00');

        gameService.getAllGames.and.resolveTo([game]);
        trackService.getAllTracks.and.resolveTo([track]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([layout]);
        sessionService.getAllSessions.and.resolveTo([older, newer]);

        await component.ngOnInit();

        expect(component.games).toEqual([game]);
        expect(component.tracks).toEqual([track]);
        expect(component.trackLayouts).toEqual([layout]);
        expect(component.sessions.map((session) => session.id)).toEqual([
            'newer',
            'older',
        ]);
    });

    it('formats selector values, filters compatible sessions and sorts laps', () => {
        const slowLap = makeLap('slow', 92000, 2);
        const fastLap = makeLap('fast', 90000, 1);
        const compatible = makeSession('compatible', [slowLap, fastLap]);
        const incompatible = makeSession(
            'incompatible',
            [],
            '2026-09-09T12:00:00',
            'other-layout',
        );

        component.games = [game];
        component.tracks = [track];
        component.trackLayouts = [layout];
        component.sessions = [compatible, incompatible];

        expect(component.getFilteredSessions()).toEqual(component.sessions);

        component.selectedSessionB = compatible;
        expect(component.getFilteredSessions(true)).toEqual([compatible]);

        component.selectedSessionB = null;
        component.selectedSessionA = compatible;
        expect(component.getFilteredSessions(false)).toEqual([compatible]);
        expect(component.getFilteredSessionStrings()[0]).toContain(
            'ACC | Red Bull Ring | Practice | Dry',
        );
        expect(component.getSelectedSessionString(compatible)).toContain(
            'Practice | Dry',
        );
        expect(component.getSelectedSessionString(null)).toBeNull();
        expect(component.getGameAbbreviationById('missing')).toBe('');
        expect(component.getTrackAbbreviationByLayoutId('missing')).toBe('');
        expect(component.capitalize('race')).toBe('Race');
        expect(component.getLapsInSessionStrings(compatible)).toEqual([
            'Lap 2 | formatted-92000',
            'Lap 1 | formatted-90000',
        ]);
        expect(component.getSelectedLapString(fastLap)).toBe(
            'Lap 1 | formatted-90000',
        );
        expect(component.getSelectedLapString(null)).toBeNull();
        expect(component.getsortedLapsInSessionByLapTime(compatible)).toEqual([
            fastLap,
            slowLap,
        ]);
        expect(component.formatSessionDate(compatible.ended_at)).toContain(
            'September 2026',
        );
    });

    it('loads the selected sessions, chooses their fastest laps and caches telemetry', async () => {
        const lapA1 = makeLap('lap-a-slow', 101000, 2);
        const lapA2 = makeLap('lap-a-fast', 99000, 1);
        const lapB = makeLap('lap-b', 102000);
        const sessionA = makeSession('session-a', [lapA1, lapA2]);
        const sessionB = makeSession('session-b', [lapB]);
        component.sessions = [sessionA, sessionB];

        sessionService.loadLapTelemetry.and.callFake(async (lapId) =>
            lapId === lapB.id ? telemetryB : telemetryA,
        );
        spyOn(component, 'updateComparisonData');
        spyOn(component, 'setTrackLayoutSVG').and.resolveTo();
        spyOn(component, 'preloadFastestLapTelemetry');

        await component.updateSelectedSessionA(sessionA.id);

        expect(component.selectedLapA).toBe(lapA2);
        expect(component.lapTelemetryA).toBe(telemetryA);
        expect(component.preloadFastestLapTelemetry).toHaveBeenCalledWith([
            lapA1,
        ]);

        await component.updateSelectedSessionB(sessionB.id);

        expect(component.selectedLapB).toBe(lapB);
        expect(component.lapTelemetryB).toBe(telemetryB);
        expect(component.setTrackLayoutSVG).toHaveBeenCalled();

        const cached = await component.loadTelemetryForLap(lapA2);

        expect(cached).toBe(telemetryA);
        expect(sessionService.loadLapTelemetry).toHaveBeenCalledTimes(2);
    });

    it('loads explicitly selected laps and clears missing or failed selections', async () => {
        const lapA = makeLap('lap-a', 99000);
        const lapB = makeLap('lap-b', 101000);

        component.selectedSessionA = makeSession('session-a', [lapA]);
        component.selectedSessionB = makeSession('session-b', [lapB]);
        component.selectedLapB = lapB;

        sessionService.loadLapTelemetry.and.callFake(async (lapId) => {
            if (lapId === lapB.id) {
                return telemetryB;
            }
            return telemetryA;
        });
        spyOn(component, 'updateComparisonData');
        spyOn(component, 'setTrackLayoutSVG').and.resolveTo();

        await component.updateSelectedLapA(lapA.id);
        await component.updateSelectedLapB(lapB.id);

        expect(component.lapTelemetryA).toBe(telemetryA);
        expect(component.lapTelemetryB).toBe(telemetryB);
        expect(component.updateComparisonData).toHaveBeenCalledTimes(2);
        expect(component.setTrackLayoutSVG).toHaveBeenCalledTimes(1);

        await component.updateSelectedLapA('missing');

        expect(component.selectedLapA).toBeNull();
        expect(component.lapTelemetryA).toEqual([]);

        component.selectedSessionB = makeSession('session-b', [lapB]);
        sessionService.loadLapTelemetry.and.rejectWith('telemetry failed');
        spyOn(console, 'error');
        component.telemetryCache.clear();

        await component.updateSelectedLapB(lapB.id);

        expect(console.error).toHaveBeenCalledWith('telemetry failed');
        expect(component.selectedLapB).toBeNull();
    });

    it('clears empty sessions and recovers when fastest-lap telemetry fails', async () => {
        const empty = makeSession('empty', []);
        const lap = makeLap('failing-lap', 100000);
        const failing = makeSession('failing', [lap]);
        component.sessions = [empty, failing];

        await component.updateSelectedSessionA(empty.id);
        await component.updateSelectedSessionB('missing');

        expect(component.selectedLapA).toBeNull();
        expect(component.selectedLapB).toBeNull();

        component.selectedSessionA = failing;
        sessionService.loadLapTelemetry.and.rejectWith('load failed');
        spyOn(console, 'error');

        await component.loadTelemetryForSession(failing, true);

        expect(console.error).toHaveBeenCalledWith('load failed');
        expect(component.lapTelemetryA).toEqual([]);

        await component.loadTelemetryForSession(empty, false);

        expect(component.lapTelemetryB).toEqual([]);
    });

    it('preloads telemetry without failing when one preload is rejected', fakeAsync(() => {
        const good = makeLap('good', 100000);
        const bad = makeLap('bad', 101000);
        sessionService.loadLapTelemetry.and.callFake((lapId) =>
            lapId === bad.id
                ? Promise.reject('preload failed')
                : Promise.resolve(telemetryA),
        );
        spyOn(console, 'error');

        component.preloadFastestLapTelemetry([good, bad]);
        flushMicrotasks();

        expect(component.telemetryCache.get(good.id)).toBe(telemetryA);
        expect(console.error).toHaveBeenCalledWith('preload failed');
    }));

    it('loads the track SVG and redraws comparison output after it renders', async () => {
        jasmine.clock().install();
        try {
            component.tracks = [track];
            component.trackLayouts = [layout];
            component.selectedSessionA = makeSession('session-a', []);
            spyOn(component, 'drawStartFinishLine');
            spyOn(component, 'updateTrackComparisonSegments');
            spyOn(component, 'updateThrottleUsageSegments');
            spyOn(component, 'updateBrakeUsageSegments');
            spyOn(component, 'updateAllCharts');

            await component.setTrackLayoutSVG();

            expect(trackMapService.getLayoutOffset).toHaveBeenCalledWith(
                'red_bull_ring',
            );
            expect(commonService.loadTrackSVG).toHaveBeenCalledWith(
                'red_bull_ring',
                256,
            );
            expect(component.isTrackClockwise).toBeFalse();
            expect(component.trackLayoutOffset).toBe(0.25);

            jasmine.clock().tick(100);

            expect(component.drawStartFinishLine).toHaveBeenCalled();
            expect(component.updateAllCharts).toHaveBeenCalled();
        } finally {
            jasmine.clock().uninstall();
        }
    });

    it('draws and delegates track geometry calculations', () => {
        const path = {
            getTotalLength: () => 100,
            getPointAtLength: (length: number) => ({
                x: length,
                y: length + 1,
            }),
        } as unknown as SVGPathElement;
        component.trackPath = new ElementRef(path);
        component.trackLayoutOffset = 0.25;
        component.isTrackClockwise = false;

        component.drawStartFinishLine();

        expect(component.startLine).toEqual({
            x1: 25,
            y1: 26,
            x2: 30,
            y2: 31,
        });
        expect(component.getTrackLayoutOffset('spa')).toBe(0.25);
        expect(component.getSegmentDashArray({ start: 0.1, end: 0.2 })).toBe(
            '10 100',
        );
        expect(component.getSegmentDashOffset({ start: 0.1, end: 0.2 })).toBe(
            -25,
        );
        expect(component.normalizeTrackPosition(1.25)).toBeCloseTo(0.25);
    });

    it('builds comparison, usage and all six chart models from telemetry', () => {
        const lapA = makeLap('lap-a', 100000);
        const lapB = makeLap('lap-b', 105000);
        component.selectedLapA = lapA;
        component.selectedLapB = lapB;
        component.lapTelemetryA = telemetryA;
        component.lapTelemetryB = telemetryB;

        const path = {
            getTotalLength: () => 1000,
            getPointAtLength: (length: number) => ({ x: length, y: length }),
        } as unknown as SVGPathElement;
        component.trackPath = new ElementRef(path);

        component.updateComparisonData();

        expect(component.trackComparisonSegments.length).toBeGreaterThan(0);
        expect(component.throttleUsageSegmentsA.length).toBe(100);
        expect(component.throttleUsageSegmentsB.length).toBe(100);
        expect(component.brakeUsageSegmentsA.length).toBe(100);
        expect(component.brakeUsageSegmentsB.length).toBe(100);
        expect(component.deltaTimeChartOptions).toBeDefined();
        expect(component.speedChartOptions?.series[0].data.length).toBe(100);
        expect(component.throttleChartOptions?.series[0].data.length).toBe(100);
        expect(component.brakeChartOptions?.series[0].data.length).toBe(100);
        expect(component.gearChartOptions?.stroke.curve).toBe('stepline');
        expect(component.rpmChartOptions?.series[0].data.length).toBe(100);

        for (const chart of [
            component.deltaTimeChartOptions,
            component.speedChartOptions,
            component.throttleChartOptions,
            component.brakeChartOptions,
            component.gearChartOptions,
            component.rpmChartOptions,
        ]) {
            const yaxis = chart!.yaxis as {
                labels: { formatter: (value: number) => string };
            };

            const tooltip = chart!.tooltip as {
                y: { formatter: (value: number) => string };
            };

            expect(yaxis.labels.formatter(12.34)).toBeDefined();
            expect(tooltip.y.formatter(12.34)).toBeDefined();
        }

        expect(unitConversionService.convert).toHaveBeenCalledWith(
            jasmine.any(Number),
            UnitType.SPEED,
        );
    });

    it('clears both comparison sides and chart models', () => {
        component.selectedSessionA = makeSession('a', []);
        component.selectedSessionB = makeSession('b', []);
        component.selectedLapA = makeLap('a', 1);
        component.selectedLapB = makeLap('b', 2);
        component.lapTelemetryA = telemetryA;
        component.lapTelemetryB = telemetryB;

        component.updateAllCharts();
        component.clearSession(true);

        expect(component.selectedSessionA).toBeNull();
        expect(component.selectedLapA).toBeNull();
        expect(component.deltaTimeChartOptions).toBeUndefined();
        expect(component.selectedSessionB).not.toBeNull();
        expect(component.selectedLapB).not.toBeNull();
        expect(component.lapTelemetryB).toEqual(telemetryB);

        component.clearSession(false);
        expect(component.selectedSessionB).toBeNull();
        expect(component.selectedLapB).toBeNull();
        expect(component.lapTelemetryB).toEqual([]);
    });

    it('handles insufficient and invalid telemetry when producing visual data', () => {
        component.updateComparisonData();

        expect(component.trackComparisonSegments).toEqual([]);
        expect(component.deltaTimeChartOptions).toBeUndefined();
        expect(component.speedChartOptions).toBeUndefined();
        expect(component.throttleChartOptions).toBeUndefined();
        expect(component.brakeChartOptions).toBeUndefined();
        expect(component.gearChartOptions).toBeUndefined();
        expect(component.rpmChartOptions).toBeUndefined();

        const invalid = [
            makeTelemetry(Number.NaN, 0, Number.NaN, 0, 0, null, null),
            makeTelemetry(Number.NaN, 1, Number.NaN, 0, 0, null, null),
        ];
        component.selectedLapA = makeLap('a', 100);
        component.selectedLapB = makeLap('b', 100);
        component.lapTelemetryA = invalid;
        component.lapTelemetryB = invalid;

        component.updateComparisonData();

        expect(
            component.getUsageSegments(invalid, (data) => data.physics.brake),
        ).toEqual([]);
    });

    it('interpolates checkpoints and averages usage values at boundaries', () => {
        const checkpoints = [
            { position: 0.2, value: 0.2 },
            { position: 0.6, value: 0.8 },
            { position: 1, value: 1 },
        ];

        expect(component.getNearestValueAtPosition(checkpoints, 0.55)).toBe(
            0.8,
        );
        expect(
            component.getNearestValueAtPosition(checkpoints, 0.1, () => false),
        ).toBe(0.2);
        expect(component.interpolateValueAtPosition(checkpoints, 0)).toBe(0.2);
        expect(component.interpolateValueAtPosition(checkpoints, 1.1)).toBe(1);
        expect(
            component.interpolateValueAtPosition(checkpoints, 0.4),
        ).toBeCloseTo(0.5);
        expect(component.interpolateUsageAtPosition(checkpoints, 0)).toBe(0.2);
        expect(component.interpolateUsageAtPosition(checkpoints, 1.1)).toBe(1);
        expect(
            component.interpolateUsageAtPosition(checkpoints, 0.4),
        ).toBeCloseTo(0.5);
        expect(component.getAverageUsageForSection(checkpoints, 0.1, 0.7)).toBe(
            0.5,
        );
        expect(
            component.getAverageUsageForSection(checkpoints, 0.7, 0.8),
        ).toBeCloseTo(0.875);
        expect(component.clampUsageValue(-1)).toBe(0);
        expect(component.clampUsageValue(2)).toBe(1);

        const valueCheckpoints = component.getTelemetryValueCheckpoints(
            [...telemetryA, makeTelemetry(Number.NaN, 2, 1, 0, 0)],
            (data) => data.physics.speed,
        );

        expect(valueCheckpoints.length).toBe(4);
        expect(valueCheckpoints[0].position).toBe(0);
    });

    it('scales elapsed checkpoints to lap time and interpolates elapsed values', () => {
        const checkpoints = component.getTelemetryCheckpoints(
            telemetryA,
            200000,
        );

        expect(checkpoints[0]).toEqual({ position: 0, elapsed: 0 });
        expect(checkpoints[checkpoints.length - 1]).toEqual({
            position: 1,
            elapsed: 200000,
        });
        expect(component.interpolateElapsedAtPosition(checkpoints, -1)).toBe(0);
        expect(component.interpolateElapsedAtPosition(checkpoints, 2)).toBe(
            200000,
        );
        expect(component.interpolateElapsedAtPosition(checkpoints, 0.5)).toBe(
            95000,
        );

        const unscaled = component.getTelemetryCheckpoints(telemetryA);

        expect(unscaled[1].elapsed).toBe(25000);
    });

    it('formats chart labels and compares lap performance', () => {
        const faster = makeLap('faster', 90000);
        const slower = makeLap('slower', 91500);

        expect(component.formatDeltaTime(0.2)).toBe('0.000');
        expect(component.formatDeltaTime(-1500)).toBe('-formatted-1500');
        expect(component.formatDeltaTime(1500)).toBe('+formatted-1500');
        expect(component.formatSpeed(123.6)).toBe('124');
        expect(component.formatPercentage(49.6)).toBe('50%');
        expect(component.formatRpm(6543.6)).toBe('6544');
        expect(component.formatGear(0)).toBe('N');
        expect(component.formatGear(-1)).toBe('R');
        expect(component.formatGear(3.2)).toBe('3');
        expect(component.isLapChanged(faster, slower)).toBeTrue();
        expect(component.isLapChanged(faster, faster)).toBeFalse();
        expect(component.isLapChanged(null, slower)).toBeTrue();
        expect(component.getLapDeltaText(faster, faster)).toBe('Identical');
        expect(component.getLapDeltaText(faster, slower)).toBe('Faster');
        expect(component.getLapDeltaText(slower, faster)).toBe(
            '+formatted-1500s',
        );
        expect(component.isLapFaster(faster, slower)).toBeTrue();
        expect(component.isLapFaster(slower, faster)).toBeFalse();
        expect(component.isLapSlower(slower, faster)).toBeTrue();
    });

    it('uses configured theme colors and falls back for missing CSS variables', () => {
        document.documentElement.style.setProperty(
            '--theme-level-2',
            '#123456',
        );

        expect(component.getThemeLevel(2, '#fallback')).toBe('#123456');
        expect(component.getThemeLevel(99, '#fallback')).toBe('#fallback');

        document.documentElement.style.removeProperty('--theme-level-2');
    });
});
