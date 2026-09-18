import {
    AfterViewChecked,
    ChangeDetectorRef,
    Component,
    ElementRef,
    OnChanges,
    OnInit,
    SimpleChanges,
    ViewChild,
} from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { Telemetry } from '../../shared/interfaces/Telemetry';
import { Card } from '../../shared/elements/card/card';
import { Common } from '../../shared/services/common';
import { DataCard } from '../../shared/elements/data-card/data-card';
import { MatProgressBar } from '@angular/material/progress-bar';
import { LapTimeFormatPipe } from '../../shared/pipes/lap-time-format-pipe';
import { LowerCasePipe, TitleCasePipe } from '@angular/common';
import { Lap } from '../../shared/interfaces/Lap';
import { TrackLayoutSVG } from '../../shared/interfaces/TrackLayoutSVG';
import { ReplaceSpecialCharactersPipe } from '../../shared/pipes/replace-special-characters-pipe';
import { environment } from '../../../environments/environment';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Router } from '@angular/router';
import { UnitConversion } from '../../shared/services/unit-conversion';
import { UnitType } from '../../shared/types/UnitConversion';
import { User } from '../../shared/services/user';

@Component({
    selector: 'app-live-session',
    imports: [
        MatIconModule,
        MatButtonModule,
        Card,
        DataCard,
        MatProgressBar,
        LapTimeFormatPipe,
        LowerCasePipe,
        TitleCasePipe,
        ReplaceSpecialCharactersPipe,
    ],
    templateUrl: './live-session.html',
    styleUrl: './live-session.scss',
})
export class LiveSession implements OnInit, OnChanges, AfterViewChecked {
    sessionStarted: boolean = false;
    unlistenTelemetry: UnlistenFn | null = null;
    unlistenLaps: UnlistenFn | null = null;
    unlistenConnectionError: UnlistenFn | null = null;

    @ViewChild('trackPath')
    trackPath?: ElementRef<SVGPathElement>;
    trackLayoutSVG?: TrackLayoutSVG = {
        path: '',
        transform: '',
    };
    startLine = {
        x1: 100,
        y1: 100,
        x2: 100,
        y2: 100,
    };
    playerMarker = {
        x: 0,
        y: 0,
    };

    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];

    currentTelemetry: Telemetry | null = null;
    laps: Lap[] = [];
    shouldAutoStartSession: boolean;

    constructor(
        private cdr: ChangeDetectorRef,
        private commonService: Common,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private router: Router,
        private unitConversionService: UnitConversion,
        private userService: User,
    ) {
        // check if the current navigation should start the session automatically
        const navigationInfo = this.router.currentNavigation()?.extras.info as
            | { autoStartSession?: boolean }
            | undefined;
        this.shouldAutoStartSession = navigationInfo?.autoStartSession === true;
    }

    async ngOnInit(): Promise<void> {
        await this.loadInitialData();

        // if shouldAutoStartSession is true then start the session automatically
        if (this.shouldAutoStartSession) {
            await this.startSession();
        }
    }

    async loadInitialData(): Promise<void> {
        [this.tracks, this.trackLayouts] = await Promise.all([
            this.trackService.getAllTracks(),
            this.trackLayoutService.getAllTrackLayouts(),
        ]);
    }

    async ngOnChanges(changes: SimpleChanges): Promise<void> {
        if (
            this.currentTelemetry?.static_info.track_name &&
            changes[this.currentTelemetry?.static_info.track_name]
        ) {
            await this.setTrackLayoutSVG();
            this.drawStartFinishLine();
        }
    }

    async setTrackLayoutSVG(): Promise<void> {
        console.log(
            'loading svg for track',
            this.currentTelemetry?.static_info.track_name,
        );
        this.trackLayoutSVG = await this.commonService.loadTrackSVG(
            this.currentTelemetry?.static_info.track_name!,
        );
        console.log('svg loaded', this.trackLayoutSVG);
    }

    drawStartFinishLine(): void {
        if (this.trackPath) {
            const path = this.trackPath.nativeElement;
            const trackLength = path.getTotalLength();
            const offset =
                environment.layoutOffsets.find(
                    (o) =>
                        o.trackName ===
                        this.currentTelemetry?.static_info.track_name.toLowerCase(),
                )?.offset ?? 0;
            const startLength = offset * trackLength;

            const point1 = path.getPointAtLength(startLength);
            const point2 = path.getPointAtLength(startLength + 5);

            this.startLine = {
                x1: point1.x,
                y1: point1.y,
                x2: point2.x,
                y2: point2.y,
            };
        }
    }

    ngAfterViewChecked(): void {
        this.drawStartFinishLine();
        this.updatePlayerMarker();
    }

    updatePlayerMarker(): void {
        if (
            this.trackLayoutSVG &&
            this.trackPath &&
            this.currentTelemetry?.session.normalized_track_position
        ) {
            const path = this.trackPath.nativeElement;
            const length = path.getTotalLength();

            const normalizedTrackPosition =
                this.currentTelemetry.session.normalized_track_position;
            const offset =
                environment.layoutOffsets.find(
                    (o) =>
                        o.trackName ===
                        this.currentTelemetry?.static_info.track_name.toLowerCase(),
                )?.offset ?? 0;

            const isTrackClockwise: boolean =
                this.tracks.find(
                    (t) =>
                        t.abbreviation.toLowerCase() ===
                        this.currentTelemetry?.static_info.track_name
                            .replaceAll(/[^a-zA-Z0-9\s]+/g, ' ')
                            .replaceAll(/\s+/g, ' ')
                            .trim()
                            .toLowerCase(),
                )?.is_clockwise ?? true;

            const pathPosition = isTrackClockwise
                ? 1 - normalizedTrackPosition
                : normalizedTrackPosition;

            const pos = (pathPosition + offset) % 1;
            const point = path.getPointAtLength(length * pos);

            this.playerMarker = {
                x: point.x,
                y: point.y,
            };
        }
    }

    // starts listening to telemetry data
    async startSession(): Promise<void> {
        let isFirstTelemetry = true;

        this.unlistenTelemetry = await listen('telemetry', async (event) => {
            const data: Telemetry = JSON.parse(event.payload as string);
            //console.log('Telemetry received:', data);
            this.currentTelemetry = data;

            if (isFirstTelemetry) {
                await this.setTrackLayoutSVG();
                this.drawStartFinishLine();
                isFirstTelemetry = false;
            }

            this.updatePlayerMarker();
            this.cdr.detectChanges();
        });

        this.unlistenLaps = await listen('lap_completed', (event) => {
            const data: Lap = event.payload as Lap;
            console.log('Lap received:', data);

            // if we get the same lap multiple times
            if (
                this.laps.findIndex((l) => l.lap_number === data.lap_number) ===
                -1
            ) {
                this.laps.push(data);
            }
        });

        // listen for telemetry connection errors and stop the session if it fails
        this.unlistenConnectionError = await listen<string>(
            'telemetry_connection_failed',
            async (event) => {
                try {
                    await invoke('stop_session');
                } finally {
                    this.resetSessionState();
                    this.commonService.openSnackBar(event.payload, 'error');
                }
            },
        );

        // pass the desired sampling rate for the telemetry
        const samplingRate =
            this.userService.getSettings().default_sampling_rate;
        await invoke('start_session', { samplingRate });

        this.sessionStarted = true;

        this.commonService.openSnackBar('Session started', 'success');
    }

    async stopSession(): Promise<void> {
        await invoke('stop_session');

        this.resetSessionState();

        this.commonService.openSnackBar('Session saved', 'success');
    }

    resetSessionState(): void {
        if (this.unlistenTelemetry) {
            this.unlistenTelemetry();
            this.unlistenTelemetry = null;
        }

        if (this.unlistenLaps) {
            this.unlistenLaps();
            this.unlistenLaps = null;
        }

        if (this.unlistenConnectionError) {
            this.unlistenConnectionError();
            this.unlistenConnectionError = null;
        }

        this.sessionStarted = false;
        this.currentTelemetry = null;
        this.laps = [];
        this.cdr.detectChanges();
    }

    getSessionStatus(): string {
        switch (this.currentTelemetry?.session.game_status) {
            case 'Off':
                return 'Session offline';
            case 'Live':
                return 'Session in progress';
            case 'Pause':
                return 'Session paused';
            case 'Replay':
                return 'Watching replay';
            default:
                return 'Session offline';
        }
    }

    getSessionStatusIconColor() {
        switch (this.currentTelemetry?.session.game_status) {
            case 'Off':
                return 'red';
            case 'Live':
                return 'green';
            case 'Pause':
                return 'gray';
            case 'Replay':
                return 'blue';
            default:
                return 'Status unknown';
        }
    }

    getGameName(): string {
        return this.currentTelemetry?.static_info.game_name ?? 'No info';
    }

    getTrackName(): string {
        return this.currentTelemetry?.static_info.track_name ?? 'No info';
    }

    getCarName(): string {
        return this.commonService.formatCarIdToCarName(
            this.currentTelemetry?.static_info.car_model ?? 'No info',
        );
    }

    getSessionType(): string {
        const isOnlineText: string = this.currentTelemetry?.static_info
            .is_online
            ? 'Online'
            : 'Offline';
        return isOnlineText + ' ' + this.currentTelemetry?.session.session_type;
    }

    getSessionWeather(): string {
        const rainIntensity = this.currentTelemetry?.session.rain_intensity;
        if (rainIntensity) {
            if (rainIntensity === 'No Rain') {
                return 'Dry';
            }

            return rainIntensity;
        }
        return 'No info';
    }

    getSessionWeatherIcon(): string {
        switch (this.currentTelemetry?.session.rain_intensity) {
            case 'No Rain':
                return 'wb_sunny';
            case 'Drizzle':
                return 'wb_cloudy';
            case 'Light Rain':
                return 'water';
            case 'Medium Rain':
                return 'water';
            case 'Heavy Rain':
                return 'waves';
            case 'Thunderstorm':
                return 'thunderstorm';
            default:
                return 'Status unknown';
        }
    }

    getSessionGrip(): string {
        return this.currentTelemetry?.session.track_grip ?? 'No info';
    }

    getSessionAirTemperature(): string {
        const temperature = this.unitConversionService.convert(
            this.currentTelemetry?.physics.air_temp ?? 0,
            UnitType.TEMPERATURE,
        );
        return `${temperature.value.toFixed(1)} ${temperature.unit}`;
    }

    getSessionWindSpeed(): string {
        const wind = this.unitConversionService.convert(
            this.currentTelemetry?.session.wind_speed ?? 0,
            UnitType.WIND,
        );
        return `${wind.value.toFixed(2)} ${wind.unit}`;
    }

    getSessionTimeRemaining(): string {
        const timeLeft: number =
            this.currentTelemetry?.session.session_time_left ?? 0;
        return this.commonService.formatMsToHoursMinutesAndSeconds(timeLeft);
    }

    getThrottlePercentage(): number {
        return Math.round((this.currentTelemetry?.physics.throttle ?? 0) * 100);
    }

    getThrottlePercentageText(): string {
        return `${this.getThrottlePercentage()}%`;
    }

    getBrakePercentage(): number {
        return Math.round((this.currentTelemetry?.physics.brake ?? 0) * 100);
    }

    getBrakePercentageText(): string {
        return `${this.getBrakePercentage()}%`;
    }

    getRpmValue(): number {
        return this.currentTelemetry?.physics.rpm ?? 0;
    }

    getMaxRpmValue(): number {
        return this.currentTelemetry?.static_info.max_rpm ?? 0;
    }

    getRpmValueText(): string {
        return this.getRpmValue().toString();
    }

    isRevReached(index: number): boolean {
        const rpmPercentage: number =
            this.getRpmValue() / this.getMaxRpmValue();

        return rpmPercentage >= (index + 1) / 12;
    }

    isPitLimiterOn(): boolean {
        return this.currentTelemetry?.physics.is_pit_limiter_on ?? false;
    }

    getSpeedText(): string {
        const physics = this.currentTelemetry?.physics;
        if (!physics || physics.is_engine_running === false) {
            return 'ENGINE<br/>OFF';
        }

        const speed = this.unitConversionService.convert(
            physics.speed,
            UnitType.SPEED,
        );
        return `<span class="font-xxl">${Math.round(speed.value)}</span><br/><span class="font-h2">${speed.unit}</span>`;
    }

    getAbsValue(): number {
        return this.currentTelemetry?.physics.abs_level ?? 0;
    }

    getGearText(): string {
        const gear: number = this.currentTelemetry?.physics.gear ?? 0;

        if (gear === 0) {
            return 'N';
        } else if (gear < 0) {
            return 'R';
        }

        return gear.toString();
    }

    getEngineMapValue(): number {
        return this.currentTelemetry?.physics.engine_map ?? 0;
    }

    getTractionControlValue(): number {
        return this.currentTelemetry?.physics.tc_level ?? 0;
    }

    getTractionControlCutValue(): number {
        return this.currentTelemetry?.physics.tc_cut_level ?? 0;
    }

    getBrakeBiasValue(): number {
        return (
            Number(this.currentTelemetry?.physics.brake_bias?.toFixed(2)) || 0
        );
    }

    getCurrentLapNumber(): number {
        return (this.currentTelemetry?.session.completed_laps ?? 0) + 1;
    }

    isCarInPitLane(): boolean {
        return this.currentTelemetry?.session.is_in_pit_lane ?? false;
    }

    getCurrentLapTime(): number {
        return this.currentTelemetry?.session.current_lap_time ?? 0;
    }

    getCurrentFlag(): string {
        const flagType: string = this.currentTelemetry?.session.flag_type ?? '';
        if (flagType === 'No Flag') {
            return 'Green';
        }

        return flagType.split(' ')[0];
    }

    getBestLapNumber(): number {
        const bestLapTime: number = this.getBestLapTime();
        return (
            this.laps.find((l) => l.lap_time === bestLapTime)?.lap_number ?? 0
        );
    }

    getBestLapTime(): number {
        const laps = [...this.laps];
        const bestLap: Lap = laps
            .filter((l) => l.is_valid)
            .sort((a, b) => a.lap_time - b.lap_time)[0];
        return bestLap ? bestLap.lap_time : 0;
    }

    isFastestLap(lapTime: number): boolean {
        const bestLapTime: number = this.getBestLapTime();
        return lapTime === bestLapTime;
    }

    getFuelAmount(): number {
        return this.currentTelemetry?.physics.fuel ?? 0;
    }

    getFuelAmountText(): string {
        const fuel = this.unitConversionService.convert(
            this.getFuelAmount(),
            UnitType.FUEL,
        );
        return `${fuel.value.toFixed(2)} ${fuel.unit}`;
    }

    getEstimatedLaps(): number {
        return this.currentTelemetry?.session.fuel_estimated_laps ?? 0;
    }

    getEstimatedLapsText(): string {
        return this.getEstimatedLaps().toFixed(1);
    }

    getTyres() {
        return [
            {
                position: 'Front Left',
                temp:
                    this.currentTelemetry?.physics.tyre_temps?.front_left ?? 0,
            },
            {
                position: 'Front Right',
                temp:
                    this.currentTelemetry?.physics.tyre_temps?.front_right ?? 0,
            },
            {
                position: 'Rear Left',
                temp: this.currentTelemetry?.physics.tyre_temps?.rear_left ?? 0,
            },
            {
                position: 'Rear Right',
                temp:
                    this.currentTelemetry?.physics.tyre_temps?.rear_right ?? 0,
            },
        ];
    }

    getTemperatureText(temperature: number): string {
        const convertedTemperature = this.unitConversionService.convert(
            temperature,
            UnitType.TEMPERATURE,
        );
        return `${convertedTemperature.value.toFixed(1)} ${convertedTemperature.unit}`;
    }

    getTyreColor(temperature: number): string {
        const minTemperature = 30;
        const maxTemperature = 120;

        const normalizedTemp = Math.max(
            0,
            Math.min(
                1,
                (temperature - minTemperature) /
                    (maxTemperature - minTemperature),
            ),
        );

        const hue = 240 - normalizedTemp * 240;

        return `hsl(${hue}, 100%, 50%)`;
    }
}
