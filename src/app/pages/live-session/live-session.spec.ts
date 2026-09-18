import { ChangeDetectorRef, ElementRef, SimpleChanges } from '@angular/core';
import { Router } from '@angular/router';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { LiveSession } from './live-session';
import { Lap } from '../../shared/interfaces/Lap';
import { Telemetry } from '../../shared/interfaces/Telemetry';
import { Track } from '../../shared/interfaces/Track';
import {
    DEFAULT_USER_SETTINGS,
    SamplingRate,
    UserSettings,
} from '../../shared/interfaces/User';
import { Common } from '../../shared/services/common';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout } from '../../shared/services/track-layout';
import { UnitConversion } from '../../shared/services/unit-conversion';
import { User } from '../../shared/services/user';
import { UnitType } from '../../shared/types/UnitConversion';

describe('LiveSession', () => {
    let cdr: jasmine.SpyObj<ChangeDetectorRef>;
    let commonService: jasmine.SpyObj<Common>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayout>;
    let router: jasmine.SpyObj<Router>;
    let unitConversionService: jasmine.SpyObj<UnitConversion>;
    let userService: jasmine.SpyObj<User>;
    let settings: UserSettings;
    let ipcCalls: Array<{ command: string; payload?: Record<string, unknown> }>;

    const clockwiseTrack: Track = {
        id: 'track-a',
        name: 'Red Bull Ring',
        abbreviation: 'Red Bull Ring',
        is_clockwise: true,
    };

    /**
     * Creates a complete `Telemetry` object with default values, optionally overridden by the provided partial values.
     * @param overrides Partial telemetry values to override the defaults.
     * @returns A complete `Telemetry` object with the specified overrides applied.
     */
    function makeTelemetry(overrides: Partial<Telemetry> = {}): Telemetry {
        const result = {
            physics: {
                throttle: 0.456,
                brake: 0.254,
                fuel: 42.345,
                gear: 3,
                rpm: 6000,
                steering_angle: 0,
                speed: 123.4,
                tyre_temps: {
                    front_left: 70,
                    front_right: 80,
                    rear_left: 90,
                    rear_right: 100,
                },
                tc_level: 2,
                tc_cut_level: 1,
                engine_map: 4,
                abs_level: 3,
                heading: 0,
                pitch: 0,
                roll: 0,
                is_pit_limiter_on: true,
                air_temp: 25,
                road_temp: 30,
                brake_bias: 54.126,
                is_ignition_on: true,
                is_starter_engine_on: false,
                is_engine_running: true,
            },
            session: {
                game_status: 'Live',
                session_type: 'Practice',
                current_lap_time: 45000,
                is_valid_lap: true,
                delta_lap_time: -100,
                last_lap_time: 90000,
                best_lap_time: 89000,
                completed_laps: 2,
                session_time_left: 600000,
                is_pitting: false,
                is_in_pit_lane: true,
                current_sector: 2,
                last_sector_time: 30000,
                tyre_compound: 'Soft',
                normalized_track_position: 0.25,
                active_cars: 20,
                position: 5,
                flag_type: 'No Flag',
                wind_speed: 5,
                wind_direction: 1,
                fuel_estimated_laps: 12.34,
                track_grip: 'Optimum',
                rain_intensity: 'No Rain',
            },
            static_info: {
                game_name: 'ACC',
                car_model: 'car_id',
                track_name: 'red_bull_ring',
                max_rpm: 9000,
                max_fuel: 100,
                is_online: true,
            },
            timestamp: 1,
        } as Telemetry;

        return {
            ...result,
            ...overrides,
            physics: { ...result.physics, ...overrides.physics },
            session: { ...result.session, ...overrides.session },
            static_info: { ...result.static_info, ...overrides.static_info },
        } as Telemetry;
    }

    /**
     * Creates a complete `Lap` object with default sector times and the specified lap number, lap time and validity.
     * @param number The lap number.
     * @param time The lap time in milliseconds.
     * @param isValid Whether the lap is valid (defaults to `true`).
     * @returns A complete `Lap` object with the specified values.
     */
    function makeLap(number: number, time: number, isValid = true): Lap {
        return {
            id: `lap-${number}`,
            session_id: 'session-a',
            lap_number: number,
            lap_time: time,
            sector1_time: 30000,
            sector2_time: 30000,
            sector3_time: 30000,
            is_valid: isValid,
        } as Lap;
    }

    /**
     * Creates a new `LiveSession` component instance with the specified auto-start behavior.
     * @param autoStart Whether the session should auto-start (defaults to `false`).
     * @returns A new `LiveSession` component instance.
     */
    function createComponent(autoStart = false): LiveSession {
        router.currentNavigation.and.returnValue(
            autoStart
                ? ({ extras: { info: { autoStartSession: true } } } as never)
                : null,
        );

        return new LiveSession(
            cdr,
            commonService,
            trackService,
            trackLayoutService,
            router,
            unitConversionService,
            userService,
        );
    }

    beforeEach(() => {
        ipcCalls = [];
        mockIPC(
            (command, payload) => {
                ipcCalls.push({
                    command,
                    payload: payload as Record<string, unknown> | undefined,
                });
                return undefined;
            },
            { shouldMockEvents: true },
        );

        settings = { ...DEFAULT_USER_SETTINGS };
        cdr = jasmine.createSpyObj<ChangeDetectorRef>('ChangeDetectorRef', [
            'detectChanges',
        ]);
        commonService = jasmine.createSpyObj<Common>('Common', [
            'loadTrackSVG',
            'openSnackBar',
            'formatCarIdToCarName',
            'formatMsToHoursMinutesAndSeconds',
        ]);
        trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        trackLayoutService = jasmine.createSpyObj<TrackLayout>('TrackLayout', [
            'getAllTrackLayouts',
        ]);
        router = jasmine.createSpyObj<Router>('Router', ['currentNavigation']);
        unitConversionService = jasmine.createSpyObj<UnitConversion>(
            'UnitConversion',
            ['convert'],
        );
        userService = jasmine.createSpyObj<User>('User', ['getSettings']);

        commonService.loadTrackSVG.and.resolveTo({
            path: 'M0 0 L1 1',
            transform: 'scale(1)',
        });
        commonService.formatCarIdToCarName.and.returnValue('Formatted Car');
        commonService.formatMsToHoursMinutesAndSeconds.and.returnValue(
            '00:10:00',
        );
        trackService.getAllTracks.and.resolveTo([clockwiseTrack]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([]);
        userService.getSettings.and.callFake(() => settings);
        unitConversionService.convert.and.callFake((value, type) => ({
            value,
            unit:
                type === UnitType.TEMPERATURE
                    ? '°C'
                    : type === UnitType.SPEED
                      ? 'km/h'
                      : type === UnitType.WIND
                        ? 'm/s'
                        : 'kg',
        }));
    });

    afterEach(() => clearMocks());

    it('loads initial data and auto-starts when requested by navigation', async () => {
        const component = createComponent(true);
        spyOn(component, 'startSession').and.resolveTo();

        await component.ngOnInit();

        expect(component.tracks).toEqual([clockwiseTrack]);
        expect(component.trackLayouts).toEqual([]);
        expect(component.startSession).toHaveBeenCalled();
    });

    it('reloads and redraws the track when its telemetry input changes', async () => {
        const component = createComponent();
        component.currentTelemetry = makeTelemetry();

        spyOn(component, 'setTrackLayoutSVG').and.resolveTo();
        spyOn(component, 'drawStartFinishLine');

        await component.ngOnChanges({
            red_bull_ring: {} as never,
        } as SimpleChanges);

        expect(component.setTrackLayoutSVG).toHaveBeenCalled();
        expect(component.drawStartFinishLine).toHaveBeenCalled();

        await component.ngOnChanges({ other: {} as never } as SimpleChanges);
        expect(component.setTrackLayoutSVG).toHaveBeenCalledTimes(1);
    });

    it('loads the SVG and draws the configured start line', async () => {
        const component = createComponent();
        component.currentTelemetry = makeTelemetry();
        const path = {
            getTotalLength: () => 100,
            getPointAtLength: (length: number) => ({
                x: length,
                y: length + 1,
            }),
        } as SVGPathElement;
        component.trackPath = new ElementRef(path);

        await component.setTrackLayoutSVG();
        component.drawStartFinishLine();

        expect(commonService.loadTrackSVG).toHaveBeenCalledWith(
            'red_bull_ring',
        );
        expect(component.trackLayoutSVG?.path).toBe('M0 0 L1 1');
        expect(component.startLine.x1).toBeCloseTo(36);
        expect(component.startLine.x2).toBeCloseTo(41);
    });

    it('updates the player marker for clockwise and counter-clockwise tracks', () => {
        const component = createComponent();
        component.currentTelemetry = makeTelemetry();
        component.tracks = [clockwiseTrack];
        component.trackPath = new ElementRef({
            getTotalLength: () => 100,
            getPointAtLength: (length: number) => ({ x: length, y: 7 }),
        } as SVGPathElement);

        component.updatePlayerMarker();
        expect(component.playerMarker.x).toBeCloseTo(11);

        component.tracks[0] = { ...clockwiseTrack, is_clockwise: false };
        component.updatePlayerMarker();

        expect(component.playerMarker.x).toBeCloseTo(61);

        component.currentTelemetry.session.normalized_track_position = 0;
        component.updatePlayerMarker();

        expect(component.playerMarker.x).toBeCloseTo(61);
    });

    it('runs view updates after the view has been checked', () => {
        const component = createComponent();

        spyOn(component, 'drawStartFinishLine');
        spyOn(component, 'updatePlayerMarker');

        component.ngAfterViewChecked();

        expect(component.drawStartFinishLine).toHaveBeenCalled();
        expect(component.updatePlayerMarker).toHaveBeenCalled();
    });

    (['low', 'medium', 'high'] as SamplingRate[]).forEach((samplingRate) => {
        it(`starts a session with the saved ${samplingRate} sampling rate`, async () => {
            settings.default_sampling_rate = samplingRate;
            const component = createComponent();

            await component.startSession();

            const call = ipcCalls.find(
                ({ command }) => command === 'start_session',
            );

            expect(call?.payload).toEqual({ samplingRate });
            expect(component.sessionStarted).toBeTrue();
            expect(commonService.openSnackBar).toHaveBeenCalledWith(
                'Session started',
                'success',
            );
        });
    });

    it('processes telemetry and ignores duplicate completed laps', async () => {
        const component = createComponent();
        component.tracks = [clockwiseTrack];

        spyOn(component, 'setTrackLayoutSVG').and.callThrough();
        spyOn(component, 'drawStartFinishLine').and.callThrough();
        spyOn(component, 'updatePlayerMarker').and.callThrough();

        await component.startSession();
        await emit('telemetry', JSON.stringify(makeTelemetry()));
        await emit(
            'telemetry',
            JSON.stringify(makeTelemetry({ timestamp: 2 })),
        );
        await emit('lap_completed', makeLap(1, 90000));
        await emit('lap_completed', makeLap(1, 91000));

        expect(component.currentTelemetry?.timestamp).toBe(2);
        expect(component.setTrackLayoutSVG).toHaveBeenCalledTimes(1);
        expect(component.updatePlayerMarker).toHaveBeenCalledTimes(2);
        expect(component.laps.length).toBe(1);
        expect(cdr.detectChanges).toHaveBeenCalledTimes(2);
    });

    it('stops and resets after a telemetry connection failure', async () => {
        const component = createComponent();

        await component.startSession();

        component.currentTelemetry = makeTelemetry();
        component.laps = [makeLap(1, 90000)];

        await emit('telemetry_connection_failed', 'Connection lost');
        await Promise.resolve();

        expect(
            ipcCalls.some(({ command }) => command === 'stop_session'),
        ).toBeTrue();
        expect(component.sessionStarted).toBeFalse();
        expect(component.currentTelemetry).toBeNull();
        expect(component.laps).toEqual([]);
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Connection lost',
            'error',
        );
    });

    it('stops a session, removes all listeners and clears its state', async () => {
        const component = createComponent();
        const telemetryUnlisten = jasmine.createSpy('telemetryUnlisten');
        const lapsUnlisten = jasmine.createSpy('lapsUnlisten');
        const errorUnlisten = jasmine.createSpy('errorUnlisten');

        component.unlistenTelemetry = telemetryUnlisten;
        component.unlistenLaps = lapsUnlisten;
        component.unlistenConnectionError = errorUnlisten;
        component.sessionStarted = true;
        component.currentTelemetry = makeTelemetry();
        component.laps = [makeLap(1, 90000)];

        await component.stopSession();

        expect(telemetryUnlisten).toHaveBeenCalled();
        expect(lapsUnlisten).toHaveBeenCalled();
        expect(errorUnlisten).toHaveBeenCalled();
        expect(component.unlistenTelemetry).toBeNull();
        expect(component.sessionStarted).toBeFalse();
        expect(cdr.detectChanges).toHaveBeenCalled();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Session saved',
            'success',
        );
    });

    it('provides status, identity, weather and session display values', () => {
        const component = createComponent();
        component.currentTelemetry = makeTelemetry();

        expect(component.getSessionStatus()).toBe('Session in progress');
        expect(component.getSessionStatusIconColor()).toBe('green');

        component.currentTelemetry.session.game_status = 'Off';
        expect(component.getSessionStatus()).toBe('Session offline');
        expect(component.getSessionStatusIconColor()).toBe('red');

        component.currentTelemetry.session.game_status = 'Pause';
        expect(component.getSessionStatus()).toBe('Session paused');
        expect(component.getSessionStatusIconColor()).toBe('gray');

        component.currentTelemetry.session.game_status = 'Replay';
        expect(component.getSessionStatus()).toBe('Watching replay');
        expect(component.getSessionStatusIconColor()).toBe('blue');

        component.currentTelemetry.session.game_status = 'Unknown';
        expect(component.getSessionStatus()).toBe('Session offline');
        expect(component.getSessionStatusIconColor()).toBe('Status unknown');

        expect(component.getGameName()).toBe('ACC');
        expect(component.getTrackName()).toBe('red_bull_ring');
        expect(component.getCarName()).toBe('Formatted Car');
        expect(component.getSessionType()).toBe('Online Practice');
        expect(component.getSessionGrip()).toBe('Optimum');
        expect(component.getSessionWeather()).toBe('Dry');
        expect(component.getSessionWeatherIcon()).toBe('wb_sunny');

        component.currentTelemetry.static_info.is_online = false;
        component.currentTelemetry.session.rain_intensity = 'Drizzle';
        expect(component.getSessionType()).toBe('Offline Practice');
        expect(component.getSessionWeather()).toBe('Drizzle');
        expect(component.getSessionWeatherIcon()).toBe('wb_cloudy');

        component.currentTelemetry.session.rain_intensity = 'Light Rain';
        expect(component.getSessionWeatherIcon()).toBe('water');

        component.currentTelemetry.session.rain_intensity = 'Medium Rain';
        expect(component.getSessionWeatherIcon()).toBe('water');

        component.currentTelemetry.session.rain_intensity = 'Heavy Rain';
        expect(component.getSessionWeatherIcon()).toBe('waves');

        component.currentTelemetry.session.rain_intensity = 'Thunderstorm';
        expect(component.getSessionWeatherIcon()).toBe('thunderstorm');

        component.currentTelemetry.session.rain_intensity = null;
        expect(component.getSessionWeather()).toBe('No info');
        expect(component.getSessionWeatherIcon()).toBe('Status unknown');

        component.currentTelemetry = null;
        expect(component.getGameName()).toBe('No info');
        expect(component.getTrackName()).toBe('No info');
        expect(component.getSessionGrip()).toBe('No info');
    });

    it('formats telemetry controls, temperatures, speed, fuel and flags', () => {
        const component = createComponent();
        component.currentTelemetry = makeTelemetry();

        expect(component.getSessionAirTemperature()).toBe('25.0 °C');
        expect(component.getSessionWindSpeed()).toBe('5.00 m/s');
        expect(component.getSessionTimeRemaining()).toBe('00:10:00');
        expect(component.getThrottlePercentage()).toBe(46);
        expect(component.getThrottlePercentageText()).toBe('46%');
        expect(component.getBrakePercentage()).toBe(25);
        expect(component.getBrakePercentageText()).toBe('25%');
        expect(component.getRpmValue()).toBe(6000);
        expect(component.getMaxRpmValue()).toBe(9000);
        expect(component.getRpmValueText()).toBe('6000');
        expect(component.isRevReached(7)).toBeTrue();
        expect(component.isRevReached(8)).toBeFalse();
        expect(component.isPitLimiterOn()).toBeTrue();
        expect(component.getSpeedText()).toContain('123');
        expect(component.getSpeedText()).toContain('km/h');
        expect(component.getAbsValue()).toBe(3);
        expect(component.getGearText()).toBe('3');
        expect(component.getEngineMapValue()).toBe(4);
        expect(component.getTractionControlValue()).toBe(2);
        expect(component.getTractionControlCutValue()).toBe(1);
        expect(component.getBrakeBiasValue()).toBe(54.13);
        expect(component.getCurrentLapNumber()).toBe(3);
        expect(component.isCarInPitLane()).toBeTrue();
        expect(component.getCurrentLapTime()).toBe(45000);
        expect(component.getCurrentFlag()).toBe('Green');

        component.currentTelemetry.session.flag_type = 'Yellow Flag';
        expect(component.getCurrentFlag()).toBe('Yellow');

        expect(component.getFuelAmount()).toBe(42.345);
        expect(component.getFuelAmountText()).toBe('42.34 kg');
        expect(component.getEstimatedLaps()).toBe(12.34);
        expect(component.getEstimatedLapsText()).toBe('12.3');
        expect(component.getTyres().map((tyre) => tyre.temp)).toEqual([
            70, 80, 90, 100,
        ]);
        expect(component.getTemperatureText(70)).toBe('70.0 °C');
        expect(component.getTyreColor(30)).toBe('hsl(240, 100%, 50%)');
        expect(component.getTyreColor(120)).toBe('hsl(0, 100%, 50%)');
        expect(component.getTyreColor(200)).toBe('hsl(0, 100%, 50%)');
    });

    it('handles neutral, reverse, engine-off and missing telemetry fallbacks', () => {
        const component = createComponent();
        component.currentTelemetry = makeTelemetry({
            physics: {
                gear: 0,
                brake_bias: null,
                tyre_temps: null,
                is_engine_running: false,
            } as never,
        });

        expect(component.getGearText()).toBe('N');

        component.currentTelemetry.physics.gear = -1;
        expect(component.getGearText()).toBe('R');

        expect(component.getSpeedText()).toBe('ENGINE<br/>OFF');
        expect(component.getBrakeBiasValue()).toBe(0);
        expect(component.getTyres().map((tyre) => tyre.temp)).toEqual([
            0, 0, 0, 0,
        ]);

        component.currentTelemetry = null;
        expect(component.getThrottlePercentage()).toBe(0);
        expect(component.getBrakePercentage()).toBe(0);
        expect(component.getRpmValue()).toBe(0);
        expect(component.getMaxRpmValue()).toBe(0);
        expect(component.getSpeedText()).toBe('ENGINE<br/>OFF');
        expect(component.getGearText()).toBe('N');
        expect(component.getCurrentFlag()).toBe('');
    });

    it('finds the best valid lap and detects fastest laps', () => {
        const component = createComponent();
        component.laps = [
            makeLap(1, 91000),
            makeLap(2, 89000),
            makeLap(3, 88000, false),
        ];

        expect(component.getBestLapTime()).toBe(89000);
        expect(component.getBestLapNumber()).toBe(2);
        expect(component.isFastestLap(89000)).toBeTrue();
        expect(component.isFastestLap(91000)).toBeFalse();

        component.laps = [];
        expect(component.getBestLapTime()).toBe(0);
        expect(component.getBestLapNumber()).toBe(0);
    });
});
