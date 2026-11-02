import {
    AfterViewInit,
    Component,
    OnDestroy,
    OnInit,
    ViewChild,
} from '@angular/core';
import { SessionCard } from '../../shared/elements/session-card/session-card';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import {
    AnalysisStatusChangedEvent,
    Session,
} from '../../shared/interfaces/Session';
import { Game } from '../../shared/interfaces/Game';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Track } from '../../shared/interfaces/Track';
import { Car } from '../../shared/interfaces/Car';
import { Game as GameService } from '../../shared/services/game';
import { Car as CarService } from '../../shared/services/car';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Session as SessionService } from '../../shared/services/session';
import { User as UserService } from '../../shared/services/user';
import { Card } from '../../shared/elements/card/card';
import { MatIconModule } from '@angular/material/icon';
import { LapTimeFormatPipe } from '../../shared/pipes/lap-time-format-pipe';
import { NgApexchartsModule } from 'ng-apexcharts';
import { MatListModule } from '@angular/material/list';
import { ChartOptions } from '../../shared/types/ChartOptions';
import { Common } from '../../shared/services/common';
import { AnalysisFeedback } from '../../shared/interfaces/AnalysisFeedback';
import { CapitalizePipe } from '../../shared/pipes/capitalize-pipe';
import { NgTemplateOutlet, TitleCasePipe } from '@angular/common';
import { MatTableDataSource, MatTableModule } from '@angular/material/table';
import { Lap } from '../../shared/interfaces/Lap';
import { MatSort, MatSortModule } from '@angular/material/sort';
import { MatButtonModule } from '@angular/material/button';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { MatProgressSpinnerModule } from '@angular/material/progress-spinner';
import { SessionAiAnalysis as SessionAiAnalysisResult } from '../../shared/interfaces/SessionAiAnalysis';

@Component({
    selector: 'app-session-analysis',
    imports: [
        SessionCard,
        Card,
        MatIconModule,
        LapTimeFormatPipe,
        NgApexchartsModule,
        MatListModule,
        TitleCasePipe,
        CapitalizePipe,
        MatTableModule,
        MatSortModule,
        MatButtonModule,
        MatProgressSpinnerModule,
        NgTemplateOutlet,
        RouterLink,
    ],
    templateUrl: './session-analysis.html',
    styleUrl: './session-analysis.scss',
})
export class SessionAnalysis implements OnInit, AfterViewInit, OnDestroy {
    @ViewChild(MatSort) sort!: MatSort;
    chartOptions!: ChartOptions;

    games: Game[] = [];
    cars: Car[] = [];
    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];
    sessions: Session[] = [];
    session: Session | null = null;
    strengthFeedbacks: AnalysisFeedback[] = [];
    weaknessFeedbacks: AnalysisFeedback[] = [];
    timeLossFeedbacks: AnalysisFeedback[] = [];
    tipFeedbacks: AnalysisFeedback[] = [];
    sessionAiAnalysis: SessionAiAnalysisResult | null = null;
    isRetryingAiAnalysis = false;
    private isDestroyed = false;

    overallSkillScore: number = 0;
    overallConsistencyScore: number = 0;
    analysisUnlisten: UnlistenFn | null = null;
    aiAnalysisUnlisten: UnlistenFn | null = null;

    showConfidenceByDefault: boolean;
    hoveredConfidenceKeys = new Set<string>();
    focusedConfidenceKeys = new Set<string>();
    pinnedConfidenceKeys = new Set<string>();

    displayedColumns: string[] = [
        'lapNumber',
        'sector1',
        'sector2',
        'sector3',
        'lapTime',
    ];

    lapsDataSource: MatTableDataSource<Lap> = new MatTableDataSource<Lap>();

    constructor(
        private route: ActivatedRoute,
        private router: Router,
        private commonService: Common,
        private gameService: GameService,
        private carService: CarService,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private sessionService: SessionService,
        private userService: UserService,
    ) {
        this.showConfidenceByDefault =
            this.userService.getSettings().show_confidence_on_analysis;
    }

    async ngOnInit(): Promise<void> {
        // listen for analysis status changes and reload the session if the status changes
        const analysisUnlisten = await listen<AnalysisStatusChangedEvent>(
            'analysis_status_changed',
            async (event) => {
                if (
                    !this.isDestroyed &&
                    event.payload.session_id === this.session?.id
                ) {
                    await this.reloadSession(event.payload.session_id);
                }
            },
        );

        if (this.isDestroyed) {
            analysisUnlisten();
            return;
        }

        this.analysisUnlisten = analysisUnlisten;

        // listen to AI analysis status changes and refresh the AI analysis if the status changes
        const aiAnalysisUnlisten =
            await this.sessionService.listenToSessionAiAnalysisStatusChanges(
                async (event) => {
                    if (
                        !this.isDestroyed &&
                        event.session_id === this.session?.id
                    ) {
                        await this.refreshSessionAiAnalysis(event.session_id);
                    }
                },
            );

        if (this.isDestroyed) {
            aiAnalysisUnlisten();
            return;
        }

        this.aiAnalysisUnlisten = aiAnalysisUnlisten;

        this.route.queryParamMap.subscribe(async (params) => {
            const id = params.get('id');

            if (!id) {
                this.router.navigate(['/sessions']);
            } else {
                await this.loadInitialData();
                this.sessionAiAnalysis = null;
                this.getSessionById(id);
                this.setChartOptions();
                try {
                    await this.refreshSessionAiAnalysis(id);
                } catch (error) {
                    this.commonService.openSnackBar(
                        'Failed to refresh session AI analysis',
                    );
                }
            }
        });
    }

    ngOnDestroy(): void {
        this.isDestroyed = true;
        this.analysisUnlisten?.();
        this.aiAnalysisUnlisten?.();
        this.analysisUnlisten = null;
        this.aiAnalysisUnlisten = null;
    }

    async loadInitialData(): Promise<void> {
        [this.games, this.cars, this.tracks, this.trackLayouts, this.sessions] =
            await Promise.all([
                this.gameService.getAllGames(),
                this.carService.getAllCars(),
                this.trackService.getAllTracks(),
                this.trackLayoutService.getAllTrackLayouts(),
                this.sessionService.getAllSessions(),
            ]);

        this.sessions.sort((a, b) => (a.ended_at < b.ended_at ? 1 : -1));
    }

    ngAfterViewInit(): void {
        this.lapsDataSource.sort = this.sort;
        this.lapsDataSource.sortingDataAccessor = (item, property) => {
            switch (property) {
                case 'lapNumber':
                    return item['lap_number'];
                case 'sector1':
                    return item['sector1_time'];
                case 'sector2':
                    return item['sector2_time'];
                case 'sector3':
                    return item['sector3_time'];
                case 'lapTime':
                    return item['lap_time'];
                default:
                    return '';
            }
        };
    }

    setChartOptions(): void {
        const lapTimes: number[] =
            this.session?.laps.flatMap((l) => l.lap_time) || [];

        const fastestLapIndex = lapTimes.indexOf(Math.min(...lapTimes));
        const theme = this.userService.getSettings().theme;
        const chartBackground = this.getThemeLevel(2, '#18181b');
        const primaryText = this.getThemeLevel(8, '#f9f9f9');
        const secondaryText = this.getThemeLevel(7, '#888888');

        this.chartOptions = {
            series: [
                {
                    name: 'Lap Time',
                    data: lapTimes,
                    color: '#fb2c36',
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
                size: 6,
                colors: '#fb2c36',
                discrete: [
                    {
                        seriesIndex: 0,
                        dataPointIndex: fastestLapIndex,
                        fillColor: '#9c47ec',
                        strokeColor: primaryText,
                        size: 8,
                    },
                ],
            },
            xaxis: {
                categories: lapTimes.map((_, i) => i + 1),
                title: {
                    text: 'Lap',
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
                },
            },
            yaxis: {
                labels: {
                    style: {
                        colors: secondaryText,
                        fontSize: '15px',
                    },
                    formatter: (val) =>
                        this.commonService.formatMillisecondsToLapTime(val),
                },
            },
            tooltip: {
                y: {
                    formatter: (val) =>
                        this.commonService.formatMillisecondsToLapTime(val),
                },
                theme,
            },
            legend: {
                show: true,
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

    getSessionById(sessionId: string): void {
        this.session = this.sessions.find((s) => s.id === sessionId)!;
        this.sortFeedbacks();
        this.updateOverallScores();
    }

    updateOverallScores(): void {
        const metrics = this.session?.analysis_metrics ?? [];
        this.overallSkillScore = metrics.length
            ? Math.round(
                  metrics.reduce((sum, item) => sum + item.value, 0) /
                      metrics.length,
              )
            : 0;
        this.overallConsistencyScore =
            metrics.find((item) => item.metrics_type === 'pace consistency')
                ?.value ?? 0;
    }

    async reloadSession(sessionId: string): Promise<void> {
        this.sessions = await this.sessionService.getAllSessions();
        this.getSessionById(sessionId);
        this.setChartOptions();
    }

    async reanalyze(): Promise<void> {
        if (!this.session) {
            return;
        }

        await this.sessionService.reanalyzeSession(this.session.id);
        this.sessionAiAnalysis = null;
        await this.reloadSession(this.session.id);
    }

    async refreshSessionAiAnalysis(sessionId: string): Promise<void> {
        const analysis =
            await this.sessionService.getSessionAiAnalysis(sessionId);
        if (this.session?.id === sessionId) {
            this.sessionAiAnalysis = analysis;
        }
    }

    async retrySessionAiAnalysis(): Promise<void> {
        if (!this.session || this.isRetryingAiAnalysis) {
            return;
        }

        this.isRetryingAiAnalysis = true;
        try {
            await this.sessionService.retrySessionAiAnalysis(this.session.id);
            await this.refreshSessionAiAnalysis(this.session.id);
        } finally {
            this.isRetryingAiAnalysis = false;
        }
    }

    getReferenceLapNumber(): number | null {
        return (
            this.session?.laps.find(
                (lap) => lap.id === this.session?.reference_lap_id,
            )?.lap_number ?? null
        );
    }

    getConfidence(confidence: number): string {
        return `${Math.round(confidence * 100)}% confidence`;
    }

    isConfidenceVisible(key: string): boolean {
        return (
            this.showConfidenceByDefault ||
            this.hoveredConfidenceKeys.has(key) ||
            this.focusedConfidenceKeys.has(key) ||
            this.pinnedConfidenceKeys.has(key)
        );
    }

    isConfidencePinned(key: string): boolean {
        return this.pinnedConfidenceKeys.has(key);
    }

    setConfidenceHovered(key: string, isHovered: boolean): void {
        this.updateConfidenceKey(this.hoveredConfidenceKeys, key, isHovered);
    }

    setConfidenceFocused(key: string, isFocused: boolean): void {
        this.updateConfidenceKey(this.focusedConfidenceKeys, key, isFocused);
    }

    toggleConfidencePinned(key: string, event?: Event): void {
        const wasPinned = this.pinnedConfidenceKeys.has(key);
        this.updateConfidenceKey(this.pinnedConfidenceKeys, key, !wasPinned);

        // if the confidence was pinned and is now unpinned,
        // remove it from the hovered and focused sets and blur the element
        if (wasPinned) {
            this.hoveredConfidenceKeys.delete(key);
            this.focusedConfidenceKeys.delete(key);

            const target = event?.currentTarget;
            if (target instanceof HTMLElement) {
                target.blur();
            }
        }
    }

    private updateConfidenceKey(
        keys: Set<string>,
        key: string,
        isActive: boolean,
    ): void {
        if (isActive) {
            keys.add(key);
        } else {
            keys.delete(key);
        }
    }

    sortFeedbacks(): void {
        this.strengthFeedbacks =
            this.session?.analysis_feedback.filter(
                (f) => f.feedback_type === 'strength',
            ) || [];
        this.weaknessFeedbacks =
            this.session?.analysis_feedback.filter(
                (f) => f.feedback_type === 'weakness',
            ) || [];
        this.timeLossFeedbacks =
            this.session?.analysis_feedback.filter(
                (f) => f.feedback_type === 'time loss',
            ) || [];
        this.tipFeedbacks =
            this.session?.analysis_feedback.filter(
                (f) => f.feedback_type === 'tip',
            ) || [];
    }

    getLapsDataSource(): MatTableDataSource<Lap> {
        const sortedLaps: Lap[] =
            this.session?.laps.sort((a, b) => a.lap_number - b.lap_number) ||
            [];

        this.lapsDataSource.data = sortedLaps;

        return this.lapsDataSource;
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

    getCarName(carId: string): string {
        return this.cars.find((c) => c.id === carId)?.name || '';
    }

    getBestLapTime(): number {
        return (
            this.session?.laps.sort((a, b) => a.lap_time - b.lap_time)[0]
                .lap_time || 0
        );
    }

    getAverageLapTime(): number {
        if (!this.session?.laps.length) {
            return 0;
        }

        const total = this.session?.laps.reduce(
            (sum, lap) => sum + lap.lap_time,
            0,
        );
        return total / this.session?.laps.length;
    }

    getConsistency(): string {
        if (!this.session?.laps.length || this.session?.laps.length < 1) {
            return '';
        }

        const times = this.session?.laps.map((l) => l.lap_time);
        const max = Math.max(...times);
        const min = Math.min(...times);
        const consistency = (min / max) * 100;

        return consistency.toFixed(1);
    }

    getValidLapsCount(): number {
        return this.session?.laps.filter((l) => l.is_valid).length || 0;
    }

    getFormattedTime(time: number): string {
        return this.commonService.formatMillisecondsToLapTime(time, true);
    }

    isFastestLap(lapTime: number): boolean {
        return lapTime === this.getBestLapTime();
    }

    isFastestSector(sectorNumber: number, sectorTime: number): boolean {
        const bestSectorTimeLap: Lap | null =
            this.session?.laps.sort((a, b) => {
                switch (sectorNumber) {
                    case 1:
                        return a.sector1_time - b.sector1_time;
                    case 2:
                        return a.sector2_time - b.sector2_time;
                    case 3:
                        return a.sector3_time - b.sector3_time;
                    default:
                        return 0;
                }
            })[0] || null;

        if (!bestSectorTimeLap) {
            return false;
        }

        const bestSectorTime: number =
            sectorNumber === 1
                ? bestSectorTimeLap.sector1_time
                : sectorNumber === 2
                  ? bestSectorTimeLap.sector2_time
                  : bestSectorTimeLap.sector3_time;

        return bestSectorTime === sectorTime;
    }
}
