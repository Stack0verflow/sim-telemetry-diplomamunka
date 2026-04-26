import { AfterViewInit, Component, OnInit, ViewChild } from '@angular/core';
import { SessionCard } from '../../shared/elements/session-card/session-card';
import { ActivatedRoute, Router } from '@angular/router';
import { Session } from '../../shared/interfaces/Session';
import { environment } from '../../../environments/environment';
import { Game } from '../../shared/interfaces/Game';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Track } from '../../shared/interfaces/Track';
import { Car } from '../../shared/interfaces/Car';
import { Card } from '../../shared/elements/card/card';
import { MatIconModule } from '@angular/material/icon';
import { LapTimeFormatPipe } from '../../shared/pipes/lap-time-format-pipe';
import { NgApexchartsModule } from 'ng-apexcharts';
import { MatListModule } from '@angular/material/list';
import { ChartOptions } from '../../shared/types/ChartOptions';
import { Common } from '../../shared/services/common';
import { AnalysisFeedback } from '../../shared/interfaces/AnalysisFeedback';
import { CapitalizePipe } from '../../shared/pipes/capitalize-pipe';
import { TitleCasePipe } from '@angular/common';
import { MatTableDataSource, MatTableModule } from '@angular/material/table';
import { Lap } from '../../shared/interfaces/Lap';
import { MatSort, MatSortModule } from '@angular/material/sort';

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
    ],
    templateUrl: './session-analysis.html',
    styleUrl: './session-analysis.scss',
})
export class SessionAnalysis implements OnInit, AfterViewInit {
    @ViewChild(MatSort) sort!: MatSort;
    chartOptions!: ChartOptions;

    session: Session | null = null;
    strengthFeedbacks: AnalysisFeedback[] = [];
    weaknessFeedbacks: AnalysisFeedback[] = [];
    timeLossFeedbacks: AnalysisFeedback[] = [];
    tipFeedbacks: AnalysisFeedback[] = [];

    overallSkillScore: number = 87;
    overallConsistencyScore: number = 76;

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
    ) {}

    ngOnInit(): void {
        this.route.queryParamMap.subscribe((params) => {
            const id = params.get('id');

            if (!id) {
                this.router.navigate(['/sessions']);
            } else {
                this.getSessionById(id);
                this.setChartOptions();
            }
        });
    }

    ngAfterViewInit(): void {
        this.lapsDataSource.sort = this.sort;
        this.lapsDataSource.sortingDataAccessor = (item, property) => {
            switch (property) {
                case 'lapNumber':
                    return item['lapNumber'];
                case 'sector1':
                    return item['sector1Time'];
                case 'sector2':
                    return item['sector2Time'];
                case 'sector3':
                    return item['sector3Time'];
                case 'lapTime':
                    return item['lapTime'];
                default:
                    return '';
            }
        };
    }

    setChartOptions(): void {
        const lapTimes: number[] =
            this.session?.laps.flatMap((l) => l.lapTime) || [];

        const fastestLapIndex = lapTimes.indexOf(Math.min(...lapTimes));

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
                background: '#18181b',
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
                        strokeColor: '#f9f9f9',
                        size: 8,
                    },
                ],
            },
            xaxis: {
                categories: lapTimes.map((_, i) => i + 1),
                title: {
                    text: 'Lap',
                    style: {
                        color: '#888888',
                        fontSize: '17px',
                        fontWeight: '400',
                    },
                },
                labels: {
                    style: {
                        colors: '#888888',
                        fontSize: '15px',
                    },
                },
            },
            yaxis: {
                labels: {
                    style: {
                        colors: '#888888',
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
                theme: 'dark',
            },
        };
    }

    getSessionById(sessionId: string): void {
        const sessions: Session[] = environment.sessions;
        this.session = sessions.find((s) => s.id === sessionId)!;
        this.sortFeedbacks();
    }

    sortFeedbacks(): void {
        this.strengthFeedbacks =
            this.session?.analysisFeedback.filter(
                (f) => f.type === 'strength',
            ) || [];
        this.weaknessFeedbacks =
            this.session?.analysisFeedback.filter(
                (f) => f.type === 'weakness',
            ) || [];
        this.timeLossFeedbacks =
            this.session?.analysisFeedback.filter(
                (f) => f.type === 'time loss',
            ) || [];
        this.tipFeedbacks =
            this.session?.analysisFeedback.filter((f) => f.type === 'tip') ||
            [];
    }

    getLapsDataSource(): MatTableDataSource<Lap> {
        const sortedLaps: Lap[] =
            this.session?.laps.sort((a, b) => a.lapNumber - b.lapNumber) || [];

        this.lapsDataSource.data = sortedLaps;

        return this.lapsDataSource;
    }

    getGameAbbreviationById(gameId: string): string {
        const games: Game[] = environment.games;
        return games.find((g) => g.id === gameId)?.abbreviation || '';
    }

    getTrackAbbreviationByLayoutId(layoutId: string): string {
        const trackLayouts: TrackLayout[] = environment.trackLayouts;
        const tracks: Track[] = environment.tracks;
        const layout = trackLayouts.find((l) => l.id === layoutId);
        return tracks.find((t) => t.id === layout?.trackId)?.abbreviation || '';
    }

    getCarNameById(carId: string): string {
        const cars: Car[] = environment.cars;
        return cars.find((c) => c.id === carId)?.name || '';
    }

    getBestLapTime(): number {
        return (
            this.session?.laps.sort((a, b) => a.lapTime - b.lapTime)[0]
                .lapTime || 0
        );
    }

    getAverageLapTime(): number {
        if (!this.session?.laps.length) {
            return 0;
        }

        const total = this.session?.laps.reduce(
            (sum, lap) => sum + lap.lapTime,
            0,
        );
        return total / this.session?.laps.length;
    }

    getConsistency(): string {
        if (!this.session?.laps.length || this.session?.laps.length < 1) {
            return '';
        }

        const times = this.session?.laps.map((l) => l.lapTime);
        const max = Math.max(...times);
        const min = Math.min(...times);
        const consistency = (min / max) * 100;

        return consistency.toFixed(1);
    }

    getValidLapsCount(): number {
        return this.session?.laps.filter((l) => l.isValid).length || 0;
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
                        return a.sector1Time - b.sector1Time;
                    case 2:
                        return a.sector2Time - b.sector2Time;
                    case 3:
                        return a.sector3Time - b.sector3Time;
                    default:
                        return 0;
                }
            })[0] || null;

        if (!bestSectorTimeLap) {
            return false;
        }

        const bestSectorTime: number =
            sectorNumber === 1
                ? bestSectorTimeLap.sector1Time
                : sectorNumber === 2
                  ? bestSectorTimeLap.sector2Time
                  : bestSectorTimeLap.sector3Time;

        return bestSectorTime === sectorTime;
    }
}
