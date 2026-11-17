import { ElementRef } from '@angular/core';
import {
    ActivatedRoute,
    convertToParamMap,
    provideRouter,
    Router,
} from '@angular/router';
import { TestBed } from '@angular/core/testing';
import { MatSort } from '@angular/material/sort';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { BehaviorSubject, EMPTY } from 'rxjs';
import { SessionAnalysis } from './session-analysis';
import { AnalysisFeedback } from '../../shared/interfaces/AnalysisFeedback';
import { Car } from '../../shared/interfaces/Car';
import { Game } from '../../shared/interfaces/Game';
import { Lap } from '../../shared/interfaces/Lap';
import { Session } from '../../shared/interfaces/Session';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import {
    DEFAULT_USER_SETTINGS,
    UserSettings,
} from '../../shared/interfaces/User';
import { Car as CarService } from '../../shared/services/car';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { User as UserService } from '../../shared/services/user';
import {
    SessionAiAnalysis as SessionAiAnalysisResult,
    SessionAiAnalysisStatusEvent,
} from '../../shared/interfaces/SessionAiAnalysis';

describe('SessionAnalysis', () => {
    let queryParams: BehaviorSubject<ReturnType<typeof convertToParamMap>>;
    let route: ActivatedRoute;
    let router: jasmine.SpyObj<Router>;
    let commonService: jasmine.SpyObj<Common>;
    let gameService: jasmine.SpyObj<GameService>;
    let carService: jasmine.SpyObj<CarService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let trackLayoutService: jasmine.SpyObj<TrackLayoutService>;
    let sessionService: jasmine.SpyObj<SessionService>;
    let userService: jasmine.SpyObj<UserService>;
    let settings: UserSettings;
    let aiStatusHandler:
        | ((event: SessionAiAnalysisStatusEvent) => void)
        | undefined;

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
        name: 'Track A',
        abbreviation: 'TA',
        is_clockwise: true,
    };
    const layout: TrackLayout = {
        id: 'layout-a',
        track_id: track.id,
        name: 'Main',
        length: 4000,
        turns: 10,
    };

    /**
     * Creates a `Lap` object with the specified values.
     * @param number The lap number.
     * @param lapTime The lap time in milliseconds.
     * @param sectors An array containing the times for each sector in milliseconds.
     * @param isValid Whether the lap is valid or not (defaults to `true`).
     * @returns A `Lap` object representing the lap with the specified values.
     */
    function makeLap(
        number: number,
        lapTime: number,
        sectors: [number, number, number],
        isValid = true,
    ): Lap {
        return {
            id: `lap-${number}`,
            session_id: 'session-a',
            lap_number: number,
            lap_time: lapTime,
            sector1_time: sectors[0],
            sector2_time: sectors[1],
            sector3_time: sectors[2],
            is_valid: isValid,
        } as Lap;
    }

    /**
     * Creates an `AnalysisFeedback` object with the specified feedback type.
     * @param feedbackType The type of feedback (e.g., 'strength', 'weakness', 'time loss', 'tip').
     * @returns An `AnalysisFeedback` object representing the specified feedback.
     */
    function makeFeedback(feedbackType: string): AnalysisFeedback {
        return {
            feedback_type: feedbackType,
            message: `${feedbackType} feedback`,
            confidence: 0.8,
            supporting_lap_ids: [],
        };
    }

    /**
     * Creates a `Session` object representing an analyzed session with the specified ID.
     * @param id The ID of the session (defaults to 'session-a').
     * @returns A `Session` object representing the analyzed session.
     */
    function makeAnalyzedSession(id = 'session-a'): Session {
        return {
            id,
            user_id: null,
            game_id: game.id,
            layout_id: layout.id,
            car_id: car.id,
            status: 'completed',
            length: 1000,
            session_type: 'practice',
            is_online: false,
            started_at: '2026-09-12T10:00:00Z',
            ended_at:
                id === 'newer'
                    ? '2026-09-13T10:00:00Z'
                    : '2026-09-12T11:00:00Z',
            conditions: 'dry',
            average_temperature: 25,
            analysis_status: 'completed',
            analysis_generated_at: '2026-09-12T12:00:00Z',
            reference_lap_id: 'lap-2',
            analysis_metrics: [
                {
                    metrics_type: 'pace consistency',
                    value: 80,
                    confidence: 0.9,
                    sample_count: 2,
                },
                {
                    metrics_type: 'braking',
                    value: 90,
                    confidence: 0.8,
                    sample_count: 2,
                },
            ],
            analysis_feedback: [
                makeFeedback('strength'),
                makeFeedback('weakness'),
                makeFeedback('time loss'),
                makeFeedback('tip'),
            ],
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            last_synced_metadata_hash: null,
            needs_setup_link_refresh: false,
            laps: [
                makeLap(2, 90000, [30000, 29000, 31000]),
                makeLap(1, 92000, [31000, 30000, 30000], false),
            ],
        };
    }

    /**
     * Creates a mock session AI analysis with the specified status.
     * @param status The status of the AI analysis.
     * @returns A `SessionAiAnalysisResult` object representing the mock AI analysis.
     */
    function makeAiAnalysis(
        status: SessionAiAnalysisResult['status'] = 'completed',
    ): SessionAiAnalysisResult {
        return {
            session_id: 'session-a',
            status,
            generation_id: 'generation-a',
            runtime_request_id: status === 'pending' ? 'request-a' : null,
            output:
                status === 'completed'
                    ? {
                          session_summary: 'A consistent session.',
                          main_strengths: ['Stable exits'],
                          main_weaknesses: ['Late brake release'],
                          prioritized_actions: [
                              {
                                  priority: 1,
                                  action: 'Release progressively.',
                                  explanation: 'This improves balance.',
                              },
                          ],
                      }
                    : null,
            error:
                status === 'failed'
                    ? {
                          code: 'generation_failed',
                          message: 'Generation failed.',
                          retryable: true,
                      }
                    : null,
            provenance: {
                model_id: 'model-a',
                model_revision: 'revision-a',
                model_sha256: 'sha256-a',
                quantization: 'Q4_K_M',
                prompt_version: 'analysis.v1',
                reasoning_mode: 'non_thinking',
                sampling_seed: null,
                requested_at: '2026-09-12T12:00:00Z',
                completed_at:
                    status === 'pending' ? null : '2026-09-12T12:01:00Z',
                latency_ms: null,
                load_duration_ms: null,
                generation_duration_ms: null,
                prompt_tokens: null,
                completion_tokens: null,
            },
        };
    }

    /**
     * Creates a `SessionAnalysis` component instance with the specified confidence display setting.
     * @param showConfidence Whether to show confidence in the analysis cards (defaults to false).
     * @returns A `SessionAnalysis` component instance.
     */
    function createComponent(showConfidence = false): SessionAnalysis {
        settings.show_confidence_on_analysis = showConfidence;

        return new SessionAnalysis(
            route,
            router,
            commonService,
            gameService,
            carService,
            trackService,
            trackLayoutService,
            sessionService,
            userService,
        );
    }

    beforeEach(() => {
        mockIPC(() => undefined, { shouldMockEvents: true });
        queryParams = new BehaviorSubject(
            convertToParamMap({ id: 'session-a' }),
        );
        route = {
            queryParamMap: queryParams.asObservable(),
        } as ActivatedRoute;
        router = jasmine.createSpyObj<Router>('Router', ['navigate']);
        commonService = jasmine.createSpyObj<Common>('Common', [
            'formatMillisecondsToLapTime',
            'formatMsToHoursMinutesAndSeconds',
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
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
            'reanalyzeSession',
            'getSessionAiAnalysis',
            'retrySessionAiAnalysis',
            'listenToSessionAiAnalysisStatusChanges',
        ]);
        userService = jasmine.createSpyObj<UserService>('User', [
            'getSettings',
            'getUnitPreference',
        ]);
        settings = { ...DEFAULT_USER_SETTINGS };

        commonService.formatMillisecondsToLapTime.and.callFake(
            (value, detailed) => `${value}${detailed ? ' detailed' : ''}`,
        );
        commonService.formatMsToHoursMinutesAndSeconds.and.returnValue(
            '00:00:01',
        );
        gameService.getAllGames.and.resolveTo([game]);
        carService.getAllCars.and.resolveTo([car]);
        trackService.getAllTracks.and.resolveTo([track]);
        trackLayoutService.getAllTrackLayouts.and.resolveTo([layout]);
        sessionService.getAllSessions.and.resolveTo([makeAnalyzedSession()]);
        sessionService.reanalyzeSession.and.resolveTo();
        sessionService.getSessionAiAnalysis.and.resolveTo(null);
        sessionService.retrySessionAiAnalysis.and.resolveTo();
        aiStatusHandler = undefined;
        sessionService.listenToSessionAiAnalysisStatusChanges.and.callFake(
            async (handler) => {
                aiStatusHandler = handler;
                return () => undefined;
            },
        );
        userService.getSettings.and.callFake(() => settings);
        userService.getUnitPreference.and.returnValue('metric');
    });

    afterEach(() => {
        document.documentElement.style.removeProperty('--theme-level-2');
        document.documentElement.style.removeProperty('--theme-level-7');
        document.documentElement.style.removeProperty('--theme-level-8');
        clearMocks();
    });

    it('shows or hides confidence according to user settings', () => {
        const visible = createComponent(true);
        expect(visible.showConfidenceByDefault).toBeTrue();
        expect(visible.isConfidenceVisible('metric:0')).toBeTrue();

        const hidden = createComponent(false);
        expect(hidden.showConfidenceByDefault).toBeFalse();
        expect(hidden.isConfidenceVisible('metric:0')).toBeFalse();
    });

    it('loads the routed session and reacts to its analysis status event', async () => {
        const component = createComponent();

        await component.ngOnInit();
        await new Promise((resolve) => setTimeout(resolve, 0));

        expect(component.session?.id).toBe('session-a');
        expect(component.chartOptions.series[0].data).toEqual([90000, 92000]);

        const reload = spyOn(component, 'reloadSession').and.resolveTo();

        await emit('analysis_status_changed', {
            session_id: 'other',
            status: 'completed',
        });
        await emit('analysis_status_changed', {
            session_id: 'session-a',
            status: 'completed',
        });
        await Promise.resolve();

        expect(reload).toHaveBeenCalledOnceWith('session-a');
    });

    it('redirects when no session id is present', async () => {
        queryParams.next(convertToParamMap({}));
        const component = createComponent();

        await component.ngOnInit();

        expect(router.navigate).toHaveBeenCalledWith(['/sessions']);
        expect(sessionService.getAllSessions).not.toHaveBeenCalled();
    });

    it('removes the analysis listener on destruction', () => {
        const component = createComponent();
        const unlisten = jasmine.createSpy('unlisten');
        const aiUnlisten = jasmine.createSpy('aiUnlisten');
        component.analysisUnlisten = unlisten;
        component.aiAnalysisUnlisten = aiUnlisten;

        component.ngOnDestroy();
        expect(unlisten).toHaveBeenCalled();
        expect(aiUnlisten).toHaveBeenCalled();

        component.analysisUnlisten = null;
        component.aiAnalysisUnlisten = null;
        component.ngOnDestroy();

        expect(unlisten).toHaveBeenCalledTimes(1);
        expect(aiUnlisten).toHaveBeenCalledTimes(1);
    });

    it('removes an AI listener that finishes registering after destruction', async () => {
        let resolveRegistration!: (unlisten: () => void) => void;
        const registration = new Promise<() => void>((resolve) => {
            resolveRegistration = resolve;
        });
        sessionService.listenToSessionAiAnalysisStatusChanges.and.returnValue(
            registration,
        );
        const component = createComponent();
        const initialization = component.ngOnInit();

        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(
            sessionService.listenToSessionAiAnalysisStatusChanges,
        ).toHaveBeenCalled();

        component.ngOnDestroy();
        const lateUnlisten = jasmine.createSpy('lateUnlisten');
        resolveRegistration(lateUnlisten);
        await initialization;

        expect(lateUnlisten).toHaveBeenCalledOnceWith();
        expect(component.aiAnalysisUnlisten).toBeNull();
        expect(sessionService.getAllSessions).not.toHaveBeenCalled();
    });

    it('loads and refreshes only the selected session AI analysis', async () => {
        const completed = makeAiAnalysis();
        sessionService.getSessionAiAnalysis.and.resolveTo(completed);
        const component = createComponent();

        await component.ngOnInit();
        await new Promise((resolve) => setTimeout(resolve, 0));

        expect(sessionService.getSessionAiAnalysis).toHaveBeenCalledWith(
            'session-a',
        );
        expect(component.sessionAiAnalysis).toEqual(completed);

        sessionService.getSessionAiAnalysis.calls.reset();
        const failed = makeAiAnalysis('failed');
        sessionService.getSessionAiAnalysis.and.resolveTo(failed);
        aiStatusHandler?.({ session_id: 'other', status: 'completed' });
        aiStatusHandler?.({ session_id: 'session-a', status: 'failed' });

        await Promise.resolve();
        await Promise.resolve();

        expect(sessionService.getSessionAiAnalysis).toHaveBeenCalledOnceWith(
            'session-a',
        );
        expect(component.sessionAiAnalysis).toEqual(failed);

        component.session = makeAnalyzedSession('other');
        sessionService.getSessionAiAnalysis.and.resolveTo(completed);
        await component.refreshSessionAiAnalysis('session-a');

        expect(component.sessionAiAnalysis).toEqual(failed);
    });

    it('retries a failed AI analysis once and refreshes its pending state', async () => {
        const component = createComponent();
        component.session = makeAnalyzedSession();
        component.sessionAiAnalysis = makeAiAnalysis('failed');
        sessionService.getSessionAiAnalysis.and.resolveTo(
            makeAiAnalysis('pending'),
        );

        await component.retrySessionAiAnalysis();

        expect(sessionService.retrySessionAiAnalysis).toHaveBeenCalledOnceWith(
            'session-a',
        );
        expect(component.sessionAiAnalysis?.status).toBe('pending');
        expect(component.isRetryingAiAnalysis).toBeFalse();

        component.isRetryingAiAnalysis = true;
        await component.retrySessionAiAnalysis();
        expect(sessionService.retrySessionAiAnalysis).toHaveBeenCalledTimes(1);

        component.isRetryingAiAnalysis = false;
        component.session = null;
        await component.retrySessionAiAnalysis();
        expect(sessionService.retrySessionAiAnalysis).toHaveBeenCalledTimes(1);
    });

    it('loads reference data and sorts sessions newest first', async () => {
        const component = createComponent();
        const olderSession = makeAnalyzedSession('older');
        const newerSession = makeAnalyzedSession('newer');

        sessionService.getAllSessions.and.resolveTo([
            olderSession,
            newerSession,
        ]);
        await component.loadInitialData();

        expect(component.games).toEqual([game]);
        expect(component.cars).toEqual([car]);
        expect(component.tracks).toEqual([track]);
        expect(component.trackLayouts).toEqual([layout]);
        expect(component.sessions.map((session) => session.id)).toEqual([
            'newer',
            'older',
        ]);
    });

    it('configures table sorting for every displayed column', () => {
        const component = createComponent();
        component.sort = {
            sortChange: EMPTY,
            initialized: EMPTY,
        } as unknown as MatSort;

        component.ngAfterViewInit();
        const accessor = component.lapsDataSource.sortingDataAccessor;
        const item = makeLap(7, 90000, [10000, 20000, 30000]);

        expect(accessor(item, 'lapNumber')).toBe(7);
        expect(accessor(item, 'sector1')).toBe(10000);
        expect(accessor(item, 'sector2')).toBe(20000);
        expect(accessor(item, 'sector3')).toBe(30000);
        expect(accessor(item, 'lapTime')).toBe(90000);
        expect(accessor(item, 'unknown')).toBe('');
    });

    it('builds chart options with theme colors and time formatters', () => {
        document.documentElement.style.setProperty(
            '--theme-level-2',
            '#222222',
        );
        document.documentElement.style.setProperty(
            '--theme-level-7',
            '#777777',
        );
        document.documentElement.style.setProperty(
            '--theme-level-8',
            '#eeeeee',
        );

        const component = createComponent();
        component.session = makeAnalyzedSession();
        component.setChartOptions();

        expect(component.chartOptions.series[0].data).toEqual([90000, 92000]);
        expect(component.chartOptions.chart.background).toBe('#222222');
        expect(
            component.chartOptions.markers.discrete?.[0].dataPointIndex,
        ).toBe(0);
        expect(component.chartOptions.xaxis.categories).toEqual([1, 2]);

        const options = component.chartOptions as any;
        expect(options.yaxis.labels.formatter(123)).toBe('123');
        expect(options.tooltip.y.formatter(456)).toBe('456');
        expect(component.getThemeLevel(99, '#fallback')).toBe('#fallback');

        component.session = null;
        component.setChartOptions();

        expect(component.chartOptions.series[0].data).toEqual([]);
    });

    it('selects a session, groups feedback and calculates scores', () => {
        const component = createComponent();
        const session = makeAnalyzedSession();
        component.sessions = [session];

        component.getSessionById(session.id);

        expect(component.session).toBe(session);
        expect(component.strengthFeedbacks.length).toBe(1);
        expect(component.weaknessFeedbacks.length).toBe(1);
        expect(component.timeLossFeedbacks.length).toBe(1);
        expect(component.tipFeedbacks.length).toBe(1);
        expect(component.overallSkillScore).toBe(85);
        expect(component.overallConsistencyScore).toBe(80);

        component.session = null;
        component.sortFeedbacks();
        component.updateOverallScores();

        expect(component.strengthFeedbacks).toEqual([]);
        expect(component.overallSkillScore).toBe(0);
        expect(component.overallConsistencyScore).toBe(0);
    });

    it('reloads and reanalyzes the selected session', async () => {
        const component = createComponent();
        const session = makeAnalyzedSession();
        component.session = session;

        spyOn(component, 'getSessionById').and.callThrough();
        spyOn(component, 'setChartOptions').and.callThrough();
        await component.reloadSession(session.id);

        expect(component.getSessionById).toHaveBeenCalledWith(session.id);
        expect(component.setChartOptions).toHaveBeenCalled();

        const reload = spyOn(component, 'reloadSession').and.resolveTo();
        component.sessionAiAnalysis = makeAiAnalysis();
        await component.reanalyze();

        expect(sessionService.reanalyzeSession).toHaveBeenCalledWith(
            session.id,
        );
        expect(reload).toHaveBeenCalledWith(session.id);
        expect(component.sessionAiAnalysis).toBeNull();

        component.session = null;
        await component.reanalyze();

        expect(sessionService.reanalyzeSession).toHaveBeenCalledTimes(1);
    });

    it('finds the reference lap and formats confidence', () => {
        const component = createComponent();
        component.session = makeAnalyzedSession();

        expect(component.getReferenceLapNumber()).toBe(2);
        expect(component.getConfidence(0.876)).toBe('88% confidence');

        component.session.reference_lap_id = 'missing';
        expect(component.getReferenceLapNumber()).toBeNull();

        component.session = null;
        expect(component.getReferenceLapNumber()).toBeNull();
    });

    it('tracks hovered, focused and pinned confidence state', () => {
        const component = createComponent(false);
        const key = 'feedback:tip:0';

        component.setConfidenceHovered(key, true);
        component.setConfidenceFocused(key, true);

        expect(component.isConfidenceVisible(key)).toBeTrue();
        expect(component.isConfidencePinned(key)).toBeFalse();

        component.toggleConfidencePinned(key);
        component.setConfidenceHovered(key, false);
        component.setConfidenceFocused(key, false);

        expect(component.isConfidencePinned(key)).toBeTrue();

        component.setConfidenceHovered(key, true);
        component.setConfidenceFocused(key, true);

        const button = document.createElement('button');
        const blur = spyOn(button, 'blur');

        component.toggleConfidencePinned(key, {
            currentTarget: button,
        } as unknown as Event);

        expect(component.isConfidenceVisible(key)).toBeFalse();
        expect(component.isConfidencePinned(key)).toBeFalse();
        expect(blur).toHaveBeenCalled();

        component.toggleConfidencePinned('no-target');
        component.toggleConfidencePinned('no-target', {
            currentTarget: {} as ElementRef,
        } as unknown as Event);
    });

    it('sorts laps and resolves related entity display values', () => {
        const component = createComponent();
        component.session = makeAnalyzedSession();
        component.games = [game];
        component.cars = [car];
        component.tracks = [track];
        component.trackLayouts = [layout];

        expect(
            component.getLapsDataSource().data.map((item) => item.lap_number),
        ).toEqual([1, 2]);
        expect(component.getGameAbbreviationById(game.id)).toBe('GA');
        expect(component.getGameAbbreviationById('missing')).toBe('');
        expect(component.getTrackAbbreviationByLayoutId(layout.id)).toBe('TA');
        expect(component.getTrackAbbreviationByLayoutId('missing')).toBe('');
        expect(component.getCarName(car.id)).toBe('Car A');
        expect(component.getCarName('missing')).toBe('');

        component.session = null;
        expect(component.getLapsDataSource().data).toEqual([]);
    });

    it('calculates lap statistics and formatting values', () => {
        const component = createComponent();
        component.session = makeAnalyzedSession();

        expect(component.getBestLapTime()).toBe(90000);
        expect(component.getAverageLapTime()).toBe(91000);
        expect(component.getConsistency()).toBe('97.8');
        expect(component.getValidLapsCount()).toBe(1);
        expect(component.getFormattedTime(90000)).toBe('90000 detailed');
        expect(component.isFastestLap(90000)).toBeTrue();
        expect(component.isFastestLap(92000)).toBeFalse();

        component.session = null;
        expect(component.getBestLapTime()).toBe(0);
        expect(component.getAverageLapTime()).toBe(0);
        expect(component.getConsistency()).toBe('');
        expect(component.getValidLapsCount()).toBe(0);
    });

    it('detects fastest sectors for every sector and handles missing laps', () => {
        const component = createComponent();
        component.session = makeAnalyzedSession();

        expect(component.isFastestSector(1, 30000)).toBeTrue();
        expect(component.isFastestSector(2, 29000)).toBeTrue();
        expect(component.isFastestSector(3, 30000)).toBeTrue();
        expect(component.isFastestSector(4, 30000)).toBeTrue();
        expect(component.isFastestSector(1, 99999)).toBeFalse();

        component.session = null;
        expect(component.isFastestSector(1, 30000)).toBeFalse();
    });

    it('renders every AI analysis state separately from telemetry insights', () => {
        TestBed.configureTestingModule({
            imports: [SessionAnalysis],
            providers: [
                provideRouter([]),
                { provide: Common, useValue: commonService },
                { provide: GameService, useValue: gameService },
                { provide: CarService, useValue: carService },
                { provide: TrackService, useValue: trackService },
                {
                    provide: TrackLayoutService,
                    useValue: trackLayoutService,
                },
                { provide: SessionService, useValue: sessionService },
                { provide: UserService, useValue: userService },
            ],
        });
        const fixture = TestBed.createComponent(SessionAnalysis);
        const component = fixture.componentInstance;
        spyOn(component, 'ngOnInit').and.resolveTo();

        component.session = makeAnalyzedSession();
        component.games = [game];
        component.cars = [car];
        component.tracks = [track];
        component.trackLayouts = [layout];
        component.setChartOptions();

        component.sessionAiAnalysis = makeAiAnalysis('completed');
        fixture.detectChanges();
        expect(fixture.nativeElement.textContent).toContain(
            'Telemetry Insights',
        );
        expect(fixture.nativeElement.textContent).toContain('AI Analysis');
        expect(fixture.nativeElement.textContent).toContain(
            'A consistent session.',
        );
        expect(fixture.nativeElement.textContent).toContain(
            'Release progressively.',
        );

        component.sessionAiAnalysis = makeAiAnalysis('pending');
        fixture.detectChanges();
        expect(fixture.nativeElement.textContent).toContain(
            'analyzing your telemetry insights',
        );

        component.sessionAiAnalysis = makeAiAnalysis('failed');
        fixture.detectChanges();
        expect(fixture.nativeElement.textContent).toContain(
            'Generation failed.',
        );
        expect(
            fixture.nativeElement.querySelector('#retry-ai-analysis-button'),
        ).not.toBeNull();

        component.sessionAiAnalysis = makeAiAnalysis('not_available');
        fixture.detectChanges();
        const settingsLink = fixture.nativeElement.querySelector(
            'a[href="/settings#local-llm-model"]',
        );
        expect(settingsLink).not.toBeNull();
    });
});
