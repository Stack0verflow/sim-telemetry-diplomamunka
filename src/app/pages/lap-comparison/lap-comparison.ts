import { Component, ElementRef, OnInit, ViewChild } from '@angular/core';
import { Selector } from '../../shared/elements/selector/selector';
import { Card } from '../../shared/elements/card/card';
import { Session } from '../../shared/interfaces/Session';
import { Game } from '../../shared/interfaces/Game';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Game as GameService } from '../../shared/services/game';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Session as SessionService } from '../../shared/services/session';
import { User as UserService } from '../../shared/services/user';
import { Common } from '../../shared/services/common';
import { Lap } from '../../shared/interfaces/Lap';
import { TrackLayoutSVG } from '../../shared/interfaces/TrackLayoutSVG';
import { environment } from '../../../environments/environment';
import { MatButtonModule } from '@angular/material/button';
import { CleanedTelemetry } from '../../shared/interfaces/Telemetry';
import { LapTimeFormatPipe } from '../../shared/pipes/lap-time-format-pipe';
import { MatExpansionModule } from '@angular/material/expansion';
import { NgApexchartsModule } from 'ng-apexcharts';
import { ChartOptions } from '../../shared/types/ChartOptions';
import { UnitConversion } from '../../shared/services/unit-conversion';
import { UnitType } from '../../shared/types/UnitConversion';
import {
    TelemetryCheckpoint,
    TrackComparisonSegment,
    TrackPathSegment,
    TrackUsageSegment,
} from '../../shared/types/TrackLayoutDisplay';

@Component({
    selector: 'app-lap-comparison',
    imports: [
        Selector,
        Card,
        MatButtonModule,
        LapTimeFormatPipe,
        MatExpansionModule,
        NgApexchartsModule,
    ],
    templateUrl: './lap-comparison.html',
    styleUrl: './lap-comparison.scss',
})
export class LapComparison implements OnInit {
    games: Game[] = [];
    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];
    sessions: Session[] = [];
    selectedSessionA: Session | null = null;
    selectedSessionB: Session | null = null;
    selectedLapA: Lap | null = null;
    selectedLapB: Lap | null = null;
    lapTelemetryA: CleanedTelemetry[] = [];
    lapTelemetryB: CleanedTelemetry[] = [];
    telemetryCache = new Map<string, CleanedTelemetry[]>();
    trackComparisonSegments: TrackComparisonSegment[] = [];
    throttleUsageSegmentsA: TrackUsageSegment[] = [];
    throttleUsageSegmentsB: TrackUsageSegment[] = [];
    brakeUsageSegmentsA: TrackUsageSegment[] = [];
    brakeUsageSegmentsB: TrackUsageSegment[] = [];
    deltaTimeChartOptions?: ChartOptions;
    speedChartOptions?: ChartOptions;
    throttleChartOptions?: ChartOptions;
    brakeChartOptions?: ChartOptions;
    gearChartOptions?: ChartOptions;
    rpmChartOptions?: ChartOptions;

    @ViewChild('trackPath')
    trackPath?: ElementRef<SVGPathElement>;
    trackLayoutSVG?: TrackLayoutSVG = {
        path: '',
        transform: '',
    };
    trackLayoutOffset = 0;
    isTrackClockwise: boolean = true;
    startLine = {
        x1: 100,
        y1: 100,
        x2: 100,
        y2: 100,
    };

    constructor(
        private commonService: Common,
        private gameService: GameService,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private sessionService: SessionService,
        private userService: UserService,
        private unitConversionService: UnitConversion,
    ) {}

    async ngOnInit(): Promise<void> {
        await this.loadInitialData();
    }

    async loadInitialData(): Promise<void> {
        [this.games, this.tracks, this.trackLayouts, this.sessions] =
            await Promise.all([
                this.gameService.getAllGames(),
                this.trackService.getAllTracks(),
                this.trackLayoutService.getAllTrackLayouts(),
                this.sessionService.getAllSessions(),
            ]);

        this.sessions.sort((a, b) => (a.ended_at < b.ended_at ? 1 : -1));
    }

    async setTrackLayoutSVG(): Promise<void> {
        const layout: TrackLayout | null =
            this.trackLayouts.find(
                (l) => l.id === this.selectedSessionA?.layout_id,
            ) ?? null;
        const track: Track | null =
            this.tracks.find((t) => t.id === layout?.track_id) ?? null;

        if (track) {
            // convert the track abbreviations
            // e.g. Red Bull Ring => "red_bull_ring"
            const trackName = track.abbreviation
                .trim()
                .toLowerCase()
                .replace(/\s+/g, '_');

            this.isTrackClockwise = track.is_clockwise;
            this.trackLayoutOffset = this.getTrackLayoutOffset(trackName);
            this.trackLayoutSVG = await this.commonService.loadTrackSVG(
                trackName,
                256,
            );

            // wait a little so the trackPath element is displayed
            setTimeout(() => {
                this.drawStartFinishLine();
                this.updateTrackComparisonSegments();
                this.updateThrottleUsageSegments();
                this.updateBrakeUsageSegments();
                this.updateAllCharts();
            }, 100);
        }
    }

    drawStartFinishLine(): void {
        if (this.trackPath) {
            const path = this.trackPath.nativeElement;
            const trackLength = path.getTotalLength();
            const startLength = this.trackLayoutOffset * trackLength;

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

    getTrackLayoutOffset(trackName: string): number {
        return (
            environment.layoutOffsets.find((o) => o.trackName === trackName)
                ?.offset ?? 0
        );
    }

    getFilteredSessionStrings(isSelectorForLapA: boolean = false): string[] {
        const filteredSessions = this.getFilteredSessions(isSelectorForLapA);
        return filteredSessions.map(
            (s) =>
                `${this.formatSessionDate(s.ended_at)} | ` +
                `${this.getGameAbbreviationById(s.game_id)} | ` +
                `${this.getTrackAbbreviationByLayoutId(s.layout_id)} | ` +
                `${this.capitalize(s.session_type)} | ` +
                `${this.capitalize(s.conditions)}`,
        );
    }

    getFilteredSessions(isSelectorForLapA: boolean = false): Session[] {
        if (isSelectorForLapA && this.selectedSessionB) {
            return this.sessions.filter(
                (s) => s.layout_id === this.selectedSessionB!.layout_id,
            );
        } else if (!isSelectorForLapA && this.selectedSessionA) {
            return this.sessions.filter(
                (s) => s.layout_id === this.selectedSessionA!.layout_id,
            );
        }

        return this.sessions;
    }

    getSelectedSessionString(session: Session | null): string | null {
        if (session === null) return null;

        return (
            `${this.formatSessionDate(session.ended_at)} | ` +
            `${this.getGameAbbreviationById(session.game_id)} | ` +
            `${this.getTrackAbbreviationByLayoutId(session.layout_id)} | ` +
            `${this.capitalize(session.session_type)} | ` +
            `${this.capitalize(session.conditions)}`
        );
    }

    clearSession(isSessionA: boolean = false): void {
        if (isSessionA) {
            this.selectedSessionA = null;
            this.selectedLapA = null;
            this.lapTelemetryA = [];
            this.trackComparisonSegments = [];
            this.throttleUsageSegmentsA = [];
            this.brakeUsageSegmentsA = [];
            this.clearAllCharts();
        } else {
            this.selectedSessionB = null;
            this.selectedLapB = null;
            this.lapTelemetryB = [];
            this.trackComparisonSegments = [];
            this.throttleUsageSegmentsB = [];
            this.brakeUsageSegmentsB = [];
            this.clearAllCharts();
        }
    }

    formatSessionDate(dateString: string): string {
        const date = new Date(dateString);
        const day = date.getDate();
        const month = date.toLocaleString('en-GB', { month: 'long' });
        const year = date.getFullYear();
        const hours = date.getHours().toString().padStart(2, '0');
        const minutes = date.getMinutes().toString().padStart(2, '0');

        return `${day} ${month} ${year}, ${hours}:${minutes}`;
    }

    getGameAbbreviationById(gameId: string): string {
        return this.games.find((g) => g.id === gameId)?.abbreviation || '';
    }

    getTrackAbbreviationByLayoutId(layoutId: string): string {
        const layout = this.trackLayouts.find((l) => l.id === layoutId);
        return (
            this.tracks.find((t) => t.id === layout?.track_id)?.abbreviation ||
            ''
        );
    }

    capitalize(value: string): string {
        return value.charAt(0).toUpperCase() + value.slice(1);
    }

    getLapsInSessionStrings(session: Session): string[] {
        return session.laps.map(
            (l) =>
                `Lap ${l.lap_number} | ` +
                `${this.commonService.formatMillisecondsToLapTime(l.lap_time)}`,
        );
    }

    getSelectedLapString(lap: Lap | null): string | null {
        if (!lap) return null;

        return (
            `Lap ${lap.lap_number} | ` +
            `${this.commonService.formatMillisecondsToLapTime(lap.lap_time)}`
        );
    }

    getsortedLapsInSessionByLapTime(session: Session): Lap[] {
        return [...session.laps].sort((a, b) => a.lap_time - b.lap_time);
    }

    async updateSelectedSessionA(selectedSessionAId: string): Promise<void> {
        this.selectedSessionA =
            this.sessions.find((s) => s.id === selectedSessionAId) ?? null;

        if (!this.selectedSessionA?.laps.length) {
            this.clearLapTelemetry(true);
            return;
        }

        await this.loadTelemetryForSession(this.selectedSessionA, true);
    }

    async updateSelectedSessionB(selectedSessionBId: string): Promise<void> {
        this.selectedSessionB =
            this.sessions.find((s) => s.id === selectedSessionBId) ?? null;

        if (!this.selectedSessionB?.laps.length) {
            this.clearLapTelemetry(false);
            return;
        }

        await this.loadTelemetryForSession(this.selectedSessionB, false);
    }

    async updateSelectedLapA(selectedLapAId: string): Promise<void> {
        const prevLap = this.selectedLapA;
        this.selectedLapA =
            this.selectedSessionA?.laps.find((l) => l.id === selectedLapAId) ??
            null;
        const selectedSessionId = this.selectedSessionA?.id;
        const selectedLapId = this.selectedLapA?.id;

        if (
            this.selectedLapB &&
            this.isLapChanged(prevLap, this.selectedLapA)
        ) {
            this.setTrackLayoutSVG();
        }

        if (!this.selectedLapA) {
            this.clearLapTelemetry(true);
            return;
        }

        try {
            const telemetry = await this.loadTelemetryForLap(this.selectedLapA);

            if (
                this.selectedSessionA?.id !== selectedSessionId ||
                this.selectedLapA?.id !== selectedLapId
            ) {
                return;
            }

            this.lapTelemetryA = telemetry;
            this.updateComparisonData();
        } catch (error) {
            console.error(error);
            this.clearLapTelemetry(true);
        }
    }

    async updateSelectedLapB(selectedLapBId: string): Promise<void> {
        const prevLap = this.selectedLapB;
        this.selectedLapB =
            this.selectedSessionB?.laps.find((l) => l.id === selectedLapBId) ??
            null;
        const selectedSessionId = this.selectedSessionB?.id;
        const selectedLapId = this.selectedLapB?.id;

        if (
            this.selectedLapA &&
            this.isLapChanged(prevLap, this.selectedLapB)
        ) {
            this.setTrackLayoutSVG();
        }

        if (!this.selectedLapB) {
            this.clearLapTelemetry(false);
            return;
        }

        try {
            const telemetry = await this.loadTelemetryForLap(this.selectedLapB);

            if (
                this.selectedSessionB?.id !== selectedSessionId ||
                this.selectedLapB?.id !== selectedLapId
            ) {
                return;
            }

            this.lapTelemetryB = telemetry;
            this.updateComparisonData();
        } catch (error) {
            console.error(error);
            this.clearLapTelemetry(false);
        }
    }

    async loadTelemetryForSession(
        session: Session,
        isSessionA: boolean,
    ): Promise<void> {
        const selectedSessionId = session.id;
        const fastestLaps = this.getsortedLapsInSessionByLapTime(session);
        const fastestLap = fastestLaps[0];

        if (!fastestLap) {
            this.clearLapTelemetry(isSessionA);
            return;
        }

        if (isSessionA) {
            this.selectedLapA = fastestLap;
        } else {
            this.selectedLapB = fastestLap;
        }

        try {
            const telemetry = await this.loadTelemetryForLap(fastestLap);

            if (
                (isSessionA &&
                    (this.selectedSessionA?.id !== selectedSessionId ||
                        this.selectedLapA?.id !== fastestLap.id)) ||
                (!isSessionA &&
                    (this.selectedSessionB?.id !== selectedSessionId ||
                        this.selectedLapB?.id !== fastestLap.id))
            ) {
                return;
            }

            if (isSessionA) {
                this.lapTelemetryA = telemetry;
            } else {
                this.lapTelemetryB = telemetry;
            }

            this.updateComparisonData();
            if (
                (isSessionA && this.selectedLapB) ||
                (!isSessionA && this.selectedLapA)
            ) {
                this.setTrackLayoutSVG();
            }
            this.preloadFastestLapTelemetry(fastestLaps.slice(1, 3));
        } catch (error) {
            console.error(error);
            this.clearLapTelemetry(isSessionA);
        }
    }

    async loadTelemetryForLap(lap: Lap): Promise<CleanedTelemetry[]> {
        const cachedTelemetry = this.telemetryCache.get(lap.id);

        if (cachedTelemetry) {
            return cachedTelemetry;
        }

        const telemetry = await this.sessionService.loadLapTelemetry(lap.id);
        this.telemetryCache.set(lap.id, telemetry);

        return telemetry;
    }

    preloadFastestLapTelemetry(laps: Lap[]): void {
        Promise.allSettled(
            laps.map((lap) => this.loadTelemetryForLap(lap)),
        ).then((results) => {
            for (const result of results) {
                if (result.status === 'rejected') {
                    console.error(result.reason);
                }
            }
        });
    }

    clearLapTelemetry(isSessionA: boolean): void {
        if (isSessionA) {
            this.selectedLapA = null;
            this.lapTelemetryA = [];
            this.trackComparisonSegments = [];
            this.throttleUsageSegmentsA = [];
            this.brakeUsageSegmentsA = [];
        } else {
            this.selectedLapB = null;
            this.lapTelemetryB = [];
            this.trackComparisonSegments = [];
            this.throttleUsageSegmentsB = [];
            this.brakeUsageSegmentsB = [];
        }

        this.clearAllCharts();
    }

    updateComparisonData(): void {
        this.updateTrackComparisonSegments();
        this.updateThrottleUsageSegments();
        this.updateBrakeUsageSegments();
        this.updateAllCharts();
    }

    updateTrackComparisonSegments(): void {
        if (
            !this.trackPath ||
            this.lapTelemetryA.length < 2 ||
            this.lapTelemetryB.length < 2
        ) {
            this.trackComparisonSegments = [];
            return;
        }

        const checkpointsA = this.getTelemetryCheckpoints(
            this.lapTelemetryA,
            this.selectedLapA?.lap_time,
        );
        const checkpointsB = this.getTelemetryCheckpoints(
            this.lapTelemetryB,
            this.selectedLapB?.lap_time,
        );

        if (checkpointsA.length < 2 || checkpointsB.length < 2) {
            this.trackComparisonSegments = [];
            return;
        }

        const sectionCount = 100;
        const segments: TrackComparisonSegment[] = [];

        // divide the track into sections and compare the elapsed time for each section
        for (let index = 0; index < sectionCount; index++) {
            const start = index / sectionCount;
            const end = (index + 1) / sectionCount;
            const sectionTimeA =
                this.interpolateElapsedAtPosition(checkpointsA, end) -
                this.interpolateElapsedAtPosition(checkpointsA, start);
            const sectionTimeB =
                this.interpolateElapsedAtPosition(checkpointsB, end) -
                this.interpolateElapsedAtPosition(checkpointsB, start);

            if (sectionTimeA === sectionTimeB) {
                continue;
            }

            // determine which lap was faster for this section
            const winner = sectionTimeA < sectionTimeB ? 'a' : 'b';
            const previousSegment = segments[segments.length - 1];

            if (previousSegment?.winner === winner) {
                previousSegment.end = end;
            } else {
                segments.push({ start, end, winner });
            }
        }

        this.trackComparisonSegments = segments;
    }

    updateThrottleUsageSegments(): void {
        this.throttleUsageSegmentsA = this.getUsageSegments(
            this.lapTelemetryA,
            (data) => data.physics.throttle,
        );
        this.throttleUsageSegmentsB = this.getUsageSegments(
            this.lapTelemetryB,
            (data) => data.physics.throttle,
        );
    }

    updateBrakeUsageSegments(): void {
        this.brakeUsageSegmentsA = this.getUsageSegments(
            this.lapTelemetryA,
            (data) => data.physics.brake,
        );
        this.brakeUsageSegmentsB = this.getUsageSegments(
            this.lapTelemetryB,
            (data) => data.physics.brake,
        );
    }

    updateAllCharts(): void {
        this.updateDeltaTimeChartOptions();
        this.updateSpeedChartOptions();
        this.updateThrottleChartOptions();
        this.updateBrakeChartOptions();
        this.updateGearChartOptions();
        this.updateRpmChartOptions();
    }

    clearAllCharts(): void {
        this.deltaTimeChartOptions = undefined;
        this.speedChartOptions = undefined;
        this.throttleChartOptions = undefined;
        this.brakeChartOptions = undefined;
        this.gearChartOptions = undefined;
        this.rpmChartOptions = undefined;
    }

    setChartOptions(
        lap1Data: number[],
        lap2Data: number[],
        categories: number[],
        yAxisLabel: string,
        yAxisFormatterFn: (val: number) => string,
        LabelFormatterFn: (val: number) => string,
        lap1Color: string = '#0EA5E9',
        lap2Color: string = '#F59E0B',
        lap1SeriesName: string = 'Lap A',
        lap2SeriesName: string = 'Lap B',
        xAxisLabel: string = 'Minisector',
    ): ChartOptions {
        const theme = this.userService.getSettings().theme;
        const chartBackground = this.getThemeLevel(2, '#18181b');
        const secondaryText = this.getThemeLevel(7, '#888888');

        return {
            series: [
                {
                    name: lap1SeriesName,
                    data: lap1Data,
                    color: lap1Color,
                },
                {
                    name: lap2SeriesName,
                    data: lap2Data,
                    color: lap2Color,
                },
            ],
            chart: {
                type: 'line',
                height: 350,
                background: chartBackground,
            },
            stroke: {
                curve: 'smooth',
                width: 3,
            },
            markers: {
                size: 0,
            },
            xaxis: {
                categories,
                title: {
                    text: xAxisLabel,
                    style: {
                        color: secondaryText,
                        fontSize: '17px',
                        fontWeight: '400',
                    },
                },
                labels: {
                    rotate: -75,
                    rotateAlways: false,
                    style: {
                        colors: secondaryText,
                        fontSize: '15px',
                    },
                },
            },
            yaxis: {
                title: {
                    text: yAxisLabel,
                    style: {
                        color: secondaryText,
                        fontSize: '17px',
                        fontWeight: '400',
                    },
                },
                labels: {
                    style: {
                        colors: secondaryText,
                        fontSize: '15px',
                    },
                    formatter: (val) => yAxisFormatterFn(val),
                },
            },
            tooltip: {
                y: {
                    formatter: (val) => LabelFormatterFn(val),
                },
                theme,
            },
            legend: {
                show: false,
            },
        };
    }

    // get the theme level color from the CSS variables, or use a fallback color if not found
    getThemeLevel(level: number, fallback: string): string {
        return (
            getComputedStyle(document.documentElement)
                .getPropertyValue(`--theme-level-${level}`)
                .trim() || fallback
        );
    }

    updateDeltaTimeChartOptions(): void {
        if (
            !this.selectedLapA ||
            !this.selectedLapB ||
            this.lapTelemetryA.length < 2 ||
            this.lapTelemetryB.length < 2
        ) {
            this.deltaTimeChartOptions = undefined;
            return;
        }

        const checkpointsA = this.getTelemetryCheckpoints(
            this.lapTelemetryA,
            this.selectedLapA.lap_time,
        );
        const checkpointsB = this.getTelemetryCheckpoints(
            this.lapTelemetryB,
            this.selectedLapB.lap_time,
        );

        if (checkpointsA.length < 2 || checkpointsB.length < 2) {
            this.deltaTimeChartOptions = undefined;
            return;
        }

        // determine which lap is faster overall
        const isLapAFaster = this.isLapSlower(
            this.selectedLapB,
            this.selectedLapA,
        );
        const fasterCheckpoints = isLapAFaster ? checkpointsA : checkpointsB;
        const otherCheckpoints = isLapAFaster ? checkpointsB : checkpointsA;
        const fasterLapName = isLapAFaster ? 'Lap A' : 'Lap B';
        const otherLapName = isLapAFaster ? 'Lap B' : 'Lap A';
        const sectionCount = 100;
        const categories = Array.from(
            { length: sectionCount },
            (_, index) => index + 1,
        );

        // create an array of zeros for the faster lap, and an array of deltas for the other lap
        const fasterData = categories.map(() => 0);
        const deltaData = categories.map((segmentNumber) => {
            const position = segmentNumber / sectionCount;
            return (
                this.interpolateElapsedAtPosition(otherCheckpoints, position) -
                this.interpolateElapsedAtPosition(fasterCheckpoints, position)
            );
        });

        // set up the chart options for the delta time chart
        const lap1Color: string = isLapAFaster ? '#0EA5E9' : '#F59E0B';
        const lap2Color: string = isLapAFaster ? '#F59E0B' : '#0EA5E9';
        this.deltaTimeChartOptions = this.setChartOptions(
            fasterData,
            deltaData,
            categories,
            'Delta',
            (val) => this.formatDeltaTime(val),
            (val) => this.formatDeltaTime(val),
            lap1Color,
            lap2Color,
            fasterLapName,
            `${otherLapName} Delta`,
        );
    }

    updateSpeedChartOptions(): void {
        if (this.lapTelemetryA.length < 2 || this.lapTelemetryB.length < 2) {
            this.speedChartOptions = undefined;
            return;
        }

        const checkpointsA = this.getTelemetryValueCheckpoints(
            this.lapTelemetryA,
            (data) => data.physics.speed,
        );
        const checkpointsB = this.getTelemetryValueCheckpoints(
            this.lapTelemetryB,
            (data) => data.physics.speed,
        );

        if (checkpointsA.length < 2 || checkpointsB.length < 2) {
            this.speedChartOptions = undefined;
            return;
        }

        const sectionCount = 100;
        const categories = Array.from(
            { length: sectionCount },
            (_, index) => index + 1,
        );

        // create an array of speed values for each lap by interpolating the speed at each minisector
        const speedDataA = categories.map((segmentNumber) => {
            const speed = this.interpolateValueAtPosition(
                checkpointsA,
                segmentNumber / sectionCount,
            );
            return this.unitConversionService.convert(speed, UnitType.SPEED)
                .value;
        });
        const speedDataB = categories.map((segmentNumber) => {
            const speed = this.interpolateValueAtPosition(
                checkpointsB,
                segmentNumber / sectionCount,
            );
            return this.unitConversionService.convert(speed, UnitType.SPEED)
                .value;
        });
        const speedUnit = this.unitConversionService.convert(
            0,
            UnitType.SPEED,
        ).unit;

        // set up the chart options for the speed chart
        this.speedChartOptions = this.setChartOptions(
            speedDataA,
            speedDataB,
            categories,
            `Speed (${speedUnit})`,
            (val) => this.formatSpeed(val),
            (val) => `${this.formatSpeed(val)} ${speedUnit}`,
        );
    }

    updateThrottleChartOptions(): void {
        if (this.lapTelemetryA.length < 2 || this.lapTelemetryB.length < 2) {
            this.throttleChartOptions = undefined;
            return;
        }

        const checkpointsA = this.getTelemetryValueCheckpoints(
            this.lapTelemetryA,
            (data) => this.clampUsageValue(data.physics.throttle) * 100,
        );
        const checkpointsB = this.getTelemetryValueCheckpoints(
            this.lapTelemetryB,
            (data) => this.clampUsageValue(data.physics.throttle) * 100,
        );

        if (checkpointsA.length < 2 || checkpointsB.length < 2) {
            this.throttleChartOptions = undefined;
            return;
        }

        const sectionCount = 100;
        const categories = Array.from(
            { length: sectionCount },
            (_, index) => index + 1,
        );

        // create an array of throttle percentages for each lap by interpolating each minisector
        const throttleDataA = categories.map((segmentNumber) =>
            this.interpolateValueAtPosition(
                checkpointsA,
                segmentNumber / sectionCount,
            ),
        );
        const throttleDataB = categories.map((segmentNumber) =>
            this.interpolateValueAtPosition(
                checkpointsB,
                segmentNumber / sectionCount,
            ),
        );

        // set up the chart options for the throttle chart
        this.throttleChartOptions = this.setChartOptions(
            throttleDataA,
            throttleDataB,
            categories,
            'Throttle (%)',
            (val) => this.formatPercentage(val),
            (val) => this.formatPercentage(val),
        );
    }

    updateBrakeChartOptions(): void {
        if (this.lapTelemetryA.length < 2 || this.lapTelemetryB.length < 2) {
            this.brakeChartOptions = undefined;
            return;
        }

        const checkpointsA = this.getTelemetryValueCheckpoints(
            this.lapTelemetryA,
            (data) => this.clampUsageValue(data.physics.brake) * 100,
        );
        const checkpointsB = this.getTelemetryValueCheckpoints(
            this.lapTelemetryB,
            (data) => this.clampUsageValue(data.physics.brake) * 100,
        );

        if (checkpointsA.length < 2 || checkpointsB.length < 2) {
            this.brakeChartOptions = undefined;
            return;
        }

        const sectionCount = 100;
        const categories = Array.from(
            { length: sectionCount },
            (_, index) => index + 1,
        );

        // create an array of brake percentages for each lap by interpolating each minisector
        const brakeDataA = categories.map((segmentNumber) =>
            this.interpolateValueAtPosition(
                checkpointsA,
                segmentNumber / sectionCount,
            ),
        );
        const brakeDataB = categories.map((segmentNumber) =>
            this.interpolateValueAtPosition(
                checkpointsB,
                segmentNumber / sectionCount,
            ),
        );

        // set up the chart options for the brake chart
        this.brakeChartOptions = this.setChartOptions(
            brakeDataA,
            brakeDataB,
            categories,
            'Brake (%)',
            (val) => this.formatPercentage(val),
            (val) => this.formatPercentage(val),
        );
    }

    updateGearChartOptions(): void {
        if (this.lapTelemetryA.length < 2 || this.lapTelemetryB.length < 2) {
            this.gearChartOptions = undefined;
            return;
        }

        const checkpointsA = this.getTelemetryValueCheckpoints(
            this.lapTelemetryA,
            (data) => data.physics.gear,
        );
        const checkpointsB = this.getTelemetryValueCheckpoints(
            this.lapTelemetryB,
            (data) => data.physics.gear,
        );

        if (checkpointsA.length < 2 || checkpointsB.length < 2) {
            this.gearChartOptions = undefined;
            return;
        }

        const sectionCount = 100;
        const categories = Array.from(
            { length: sectionCount },
            (_, index) => index + 1,
        );

        // gear is a discrete value, so use the closest sample instead of interpolating
        const gearDataA = categories.map((segmentNumber) =>
            this.getNearestValueAtPosition(
                checkpointsA,
                segmentNumber / sectionCount,
                (value) => this.formatGear(value) !== 'N',
            ),
        );
        const gearDataB = categories.map((segmentNumber) =>
            this.getNearestValueAtPosition(
                checkpointsB,
                segmentNumber / sectionCount,
                (value) => this.formatGear(value) !== 'N',
            ),
        );

        // set up the chart options for the gear chart
        this.gearChartOptions = this.setChartOptions(
            gearDataA,
            gearDataB,
            categories,
            'Gear',
            (val) => this.formatGear(val),
            (val) => this.formatGear(val),
        );
        this.gearChartOptions.stroke.curve = 'stepline';
    }

    updateRpmChartOptions(): void {
        if (this.lapTelemetryA.length < 2 || this.lapTelemetryB.length < 2) {
            this.rpmChartOptions = undefined;
            return;
        }

        const checkpointsA = this.getTelemetryValueCheckpoints(
            this.lapTelemetryA,
            (data) => data.physics.rpm,
        );
        const checkpointsB = this.getTelemetryValueCheckpoints(
            this.lapTelemetryB,
            (data) => data.physics.rpm,
        );

        if (checkpointsA.length < 2 || checkpointsB.length < 2) {
            this.rpmChartOptions = undefined;
            return;
        }

        const sectionCount = 100;
        const categories = Array.from(
            { length: sectionCount },
            (_, index) => index + 1,
        );

        // create an array of RPM values for each lap by interpolating each minisector
        const rpmDataA = categories.map((segmentNumber) =>
            this.interpolateValueAtPosition(
                checkpointsA,
                segmentNumber / sectionCount,
            ),
        );
        const rpmDataB = categories.map((segmentNumber) =>
            this.interpolateValueAtPosition(
                checkpointsB,
                segmentNumber / sectionCount,
            ),
        );

        // set up the chart options for the RPM chart
        this.rpmChartOptions = this.setChartOptions(
            rpmDataA,
            rpmDataB,
            categories,
            'RPM',
            (val) => this.formatRpm(val),
            (val) => `${this.formatRpm(val)} RPM`,
        );
    }

    getNearestValueAtPosition(
        checkpoints: { position: number; value: number }[],
        position: number,
        isAllowedValue: (value: number) => boolean = () => true,
    ): number {
        const allowedCheckpoints = checkpoints.filter((checkpoint) =>
            isAllowedValue(checkpoint.value),
        );
        const nearestCheckpoints =
            allowedCheckpoints.length > 0 ? allowedCheckpoints : checkpoints;

        return nearestCheckpoints.reduce((nearest, checkpoint) => {
            const nearestDistance = Math.abs(nearest.position - position);
            const checkpointDistance = Math.abs(checkpoint.position - position);

            return checkpointDistance < nearestDistance ? checkpoint : nearest;
        }).value;
    }

    getTelemetryValueCheckpoints(
        telemetry: CleanedTelemetry[],
        getValue: (data: CleanedTelemetry) => number,
    ): { position: number; value: number }[] {
        return telemetry
            .map((data) => ({
                position: data.session.normalized_track_position,
                value: getValue(data),
            }))
            .filter(
                (checkpoint) =>
                    Number.isFinite(checkpoint.position) &&
                    Number.isFinite(checkpoint.value),
            )
            .sort((a, b) => a.position - b.position);
    }

    interpolateValueAtPosition(
        checkpoints: { position: number; value: number }[],
        position: number,
    ): number {
        if (position <= checkpoints[0].position) {
            return checkpoints[0].value;
        }

        const lastCheckpoint = checkpoints[checkpoints.length - 1];

        if (position >= lastCheckpoint.position) {
            return lastCheckpoint.value;
        }

        // interpolate between checkpoints to find the value at the given position
        for (let index = 1; index < checkpoints.length; index++) {
            const previous = checkpoints[index - 1];
            const next = checkpoints[index];

            if (position <= next.position) {
                const distance = next.position - previous.position;

                if (distance <= 0) {
                    return next.value;
                }

                // calculate the progress between the two checkpoints
                const progress = (position - previous.position) / distance;
                return (
                    previous.value + (next.value - previous.value) * progress
                );
            }
        }

        return lastCheckpoint.value;
    }

    getUsageSegments(
        telemetry: CleanedTelemetry[],
        getValue: (data: CleanedTelemetry) => number,
    ): TrackUsageSegment[] {
        if (telemetry.length < 2) {
            return [];
        }

        // create checkpoints with normalized track position and usage value
        // filtering is needed to remove any invalid data points
        // sorting is needed to ensure the checkpoints are in order of track position
        const checkpoints = telemetry
            .map((data) => ({
                position: data.session.normalized_track_position,
                value: this.clampUsageValue(getValue(data)),
            }))
            .filter(
                (checkpoint) =>
                    Number.isFinite(checkpoint.position) &&
                    Number.isFinite(checkpoint.value),
            )
            .sort((a, b) => a.position - b.position);

        if (checkpoints.length < 2) {
            return [];
        }

        const sectionCount = 100;
        const segments: TrackUsageSegment[] = [];

        // divide the track into sections and interpolate the usage value for each section
        for (let index = 0; index < sectionCount; index++) {
            const start = index / sectionCount;
            const end = (index + 1) / sectionCount;
            const value = this.getAverageUsageForSection(
                checkpoints,
                start,
                end,
            );

            segments.push({ start, end, value });
        }

        return segments;
    }

    getAverageUsageForSection(
        checkpoints: { position: number; value: number }[],
        start: number,
        end: number,
    ): number {
        const valuesInSection = checkpoints
            .filter(
                (checkpoint) =>
                    checkpoint.position >= start && checkpoint.position < end,
            )
            .map((checkpoint) => checkpoint.value);

        if (valuesInSection.length === 0) {
            return this.interpolateUsageAtPosition(
                checkpoints,
                start + (end - start) / 2,
            );
        }

        const total = valuesInSection.reduce((sum, value) => sum + value, 0);
        return this.clampUsageValue(total / valuesInSection.length);
    }

    interpolateUsageAtPosition(
        checkpoints: { position: number; value: number }[],
        position: number,
    ): number {
        if (position <= checkpoints[0].position) {
            return checkpoints[0].value;
        }

        const lastCheckpoint = checkpoints[checkpoints.length - 1];

        if (position >= lastCheckpoint.position) {
            return lastCheckpoint.value;
        }

        // interpolate between checkpoints to find the usage value at the given position
        for (let index = 1; index < checkpoints.length; index++) {
            const previous = checkpoints[index - 1];
            const next = checkpoints[index];

            if (position <= next.position) {
                const distance = next.position - previous.position;

                if (distance <= 0) {
                    return next.value;
                }

                // calculate the progress between the two checkpoints
                const progress = (position - previous.position) / distance;
                return this.clampUsageValue(
                    previous.value + (next.value - previous.value) * progress,
                );
            }
        }

        return lastCheckpoint.value;
    }

    // makes sure the usage value is between 0 and 1, as it should be a percentage
    clampUsageValue(value: number): number {
        return Math.min(Math.max(value, 0), 1);
    }

    getTelemetryCheckpoints(
        telemetry: CleanedTelemetry[],
        lapTime?: number,
    ): TelemetryCheckpoint[] {
        const firstTimestamp = telemetry[0].timestamp;
        const lastTimestamp = telemetry[telemetry.length - 1].timestamp;
        const telemetryDuration = lastTimestamp - firstTimestamp;
        const elapsedScale =
            Number.isFinite(lapTime) && telemetryDuration > 0
                ? (lapTime as number) / telemetryDuration
                : 1;
        const telemetryCheckpoints = telemetry.map((data) => ({
            position: data.session.normalized_track_position,
            elapsed: (data.timestamp - firstTimestamp) * elapsedScale,
        }));
        const checkpoints = Number.isFinite(lapTime)
            ? [
                  { position: 0, elapsed: 0 },
                  ...telemetryCheckpoints,
                  { position: 1, elapsed: lapTime as number },
              ]
            : telemetryCheckpoints;

        // create checkpoints with normalized track position and elapsed time
        // filtering is needed to remove any invalid data points
        // sorting is needed to ensure the checkpoints are in order of track position
        return checkpoints
            .filter(
                (checkpoint) =>
                    Number.isFinite(checkpoint.position) &&
                    Number.isFinite(checkpoint.elapsed),
            )
            .sort((a, b) => a.position - b.position);
    }

    interpolateElapsedAtPosition(
        checkpoints: TelemetryCheckpoint[],
        position: number,
    ): number {
        if (position <= checkpoints[0].position) {
            return checkpoints[0].elapsed;
        }

        const lastCheckpoint = checkpoints[checkpoints.length - 1];

        if (position >= lastCheckpoint.position) {
            return lastCheckpoint.elapsed;
        }

        // interpolate between checkpoints to find the elapsed time at the given position
        for (let index = 1; index < checkpoints.length; index++) {
            const previous = checkpoints[index - 1];
            const next = checkpoints[index];

            if (position <= next.position) {
                const distance = next.position - previous.position;

                if (distance <= 0) {
                    return next.elapsed;
                }

                // calculate the progress between the two checkpoints
                const progress = (position - previous.position) / distance;
                return (
                    previous.elapsed +
                    (next.elapsed - previous.elapsed) * progress
                );
            }
        }

        return lastCheckpoint.elapsed;
    }

    // converts a normalized segment into an actual track path length
    getSegmentDashArray(segment: TrackPathSegment): string {
        const trackLength = this.trackPath?.nativeElement.getTotalLength() ?? 0;
        const segmentLength = (segment.end - segment.start) * trackLength;

        return `${segmentLength} ${trackLength}`;
    }

    // moves the dashed overlay to the correct position on the track path
    getSegmentDashOffset(segment: TrackPathSegment): number {
        const trackLength = this.trackPath?.nativeElement.getTotalLength() ?? 0;
        const segmentStart = this.isTrackClockwise
            ? 1 - segment.end
            : segment.start;
        const offsetStart = this.normalizeTrackPosition(
            segmentStart + this.trackLayoutOffset,
        );

        return -(offsetStart * trackLength);
    }

    normalizeTrackPosition(position: number): number {
        return ((position % 1) + 1) % 1;
    }

    formatDeltaTime(deltaTimeInMillis: number): string {
        const roundedDeltaTime = Math.round(deltaTimeInMillis);

        if (roundedDeltaTime === 0) {
            return '0.000';
        }

        const sign = roundedDeltaTime < 0 ? '-' : '+';
        const formattedDelta = this.commonService.formatMillisecondsToLapTime(
            Math.abs(roundedDeltaTime),
            true,
        );

        return `${sign}${formattedDelta}`;
    }

    formatSpeed(speed: number): string {
        return Math.round(speed).toString();
    }

    formatPercentage(value: number): string {
        return `${Math.round(value)}%`;
    }

    formatRpm(rpm: number): string {
        return Math.round(rpm).toString();
    }

    formatGear(gear: number): string {
        const roundedGear = Math.round(gear);

        if (roundedGear === 0) {
            return 'N';
        }

        if (roundedGear < 0) {
            return 'R';
        }

        return roundedGear.toString();
    }

    isLapChanged(lap1: Lap | null, lap2: Lap | null): boolean {
        if (lap1 && lap2) {
            return lap1.id !== lap2.id;
        }

        return true;
    }

    getLapDeltaText(lap1: Lap, lap2: Lap): string {
        if (lap1.lap_time === lap2.lap_time) return 'Identical';
        if (this.isLapFaster(lap1, lap2)) return 'Faster';
        return `+${this.commonService.formatMillisecondsToLapTime(lap1.lap_time - lap2.lap_time, true)}s`;
    }

    isLapFaster(lap1: Lap, lap2: Lap): boolean {
        return lap1.lap_time < lap2.lap_time;
    }

    isLapSlower(lap1: Lap, lap2: Lap): boolean {
        return lap1.lap_time > lap2.lap_time;
    }
}
