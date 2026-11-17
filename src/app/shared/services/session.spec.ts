import { provideHttpClient } from '@angular/common/http';
import {
    HttpTestingController,
    provideHttpClientTesting,
} from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';

import { environment } from '../../../environments/environment';
import { Session as SessionInterface } from '../interfaces/Session';
import { SessionUpsertRequest } from '../interfaces/SessionApi';
import { Session } from './session';

describe('Session', () => {
    let service: Session;
    let httpTesting: HttpTestingController;
    let calls: Array<{ command: string; payload?: Record<string, unknown> }>;

    /**
     * Creates a `SessionUpsertRequest` object with example data.
     */
    function makeUpsertRequest(): SessionUpsertRequest {
        return {
            id: '00000000-0000-0000-0000-000000000001',
            gameId: '00000000-0000-0000-0000-000000000002',
            layoutId: '00000000-0000-0000-0000-000000000003',
            carId: 'example_car',
            status: 'completed',
            length: 3600000,
            sessionType: 'practice',
            isOnline: false,
            startedAt: '2026-10-12T16:00:00Z',
            endedAt: '2026-10-12T17:00:00Z',
            conditions: 'dry',
            averageTemperature: 24.5,
            analysisStatus: 'completed',
            analysisGeneratedAt: '2026-10-12T17:01:00Z',
            referenceLapId: '00000000-0000-0000-0000-000000000004',
            analysisMetrics: [
                {
                    metrics_type: 'consistency',
                    value: 92,
                    raw_value: 91.7,
                    unit: null,
                    confidence: 0.95,
                    sample_count: 8,
                },
            ],
            analysisFeedback: [
                {
                    feedback_type: 'braking',
                    message: 'Brake slightly earlier.',
                    corner: 3,
                    severity: 'medium',
                    confidence: 0.87,
                    estimated_time_loss: 120,
                    evidence: 'Late brake release',
                    supporting_lap_ids: [
                        '00000000-0000-0000-0000-000000000004',
                    ],
                    track_position_start: 0.21,
                    track_position_end: 0.24,
                },
            ],
            laps: [
                {
                    id: '00000000-0000-0000-0000-000000000004',
                    lapNumber: 1,
                    lapTime: 92340,
                    sector1Time: 30120,
                    sector2Time: 31040,
                    sector3Time: 31180,
                    isValid: true,
                    setupId: null,
                    trackConditions: 'dry',
                    weather: 'clear',
                    airTemperature: 22.5,
                    trackTemperature: 31.2,
                    gripLevel: 'optimum',
                    rubberLevel: 0.8,
                    windSpeed: 2.4,
                    windDirection: 'NW',
                },
            ],
            metadataHash:
                'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
            isPublic: false,
        };
    }

    /**
     * Creates the local session matching the official metadata hash fixture.
     */
    function makeLocalSession(): SessionInterface {
        return {
            id: '00000000-0000-0000-0000-000000000001',
            user_id: null,
            game_id: '00000000-0000-0000-0000-000000000002',
            layout_id: '00000000-0000-0000-0000-000000000003',
            car_id: 'example_car',
            status: 'completed',
            length: 3600000,
            session_type: 'practice',
            is_online: false,
            started_at: '2026-10-12T16:00:00Z',
            ended_at: '2026-10-12T17:00:00Z',
            conditions: 'dry',
            average_temperature: 24.5,
            analysis_status: 'pending' as never,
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
            laps: [],
        };
    }

    beforeEach(() => {
        calls = [];
        mockIPC(
            (command, payload) => {
                calls.push({
                    command,
                    payload: payload as Record<string, unknown> | undefined,
                });
                return [];
            },
            { shouldMockEvents: true },
        );
        TestBed.configureTestingModule({
            providers: [provideHttpClient(), provideHttpClientTesting()],
        });
        service = TestBed.inject(Session);
        httpTesting = TestBed.inject(HttpTestingController);
    });

    afterEach(() => {
        httpTesting.verify();
        clearMocks();
    });

    it('forwards every session command and identifier', async () => {
        expect(await service.getAllSessions()).toEqual([]);
        await service.getSessionById('session-a');
        expect(await service.loadLapTelemetry('lap-a')).toEqual([]);

        await service.updateSyncMetadata([
            {
                id: 'session-a',
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: 'user-a',
                server_is_public: false,
                last_synced_metadata_hash: 'hash-a',
                needs_setup_link_refresh: false,
            },
        ]);

        await service.reanalyzeSession('session-a');
        await service.getSessionAiAnalysis('session-a');
        await service.retrySessionAiAnalysis('session-a');

        expect(calls).toEqual([
            { command: 'get_all_sessions', payload: {} },
            {
                command: 'get_session_by_id',
                payload: { sessionId: 'session-a' },
            },
            { command: 'load_lap_telemetry', payload: { lapId: 'lap-a' } },
            {
                command: 'update_session_sync_metadata',
                payload: {
                    updates: [
                        {
                            id: 'session-a',
                            is_synced: true,
                            sync_excluded: false,
                            sync_owner_id: 'user-a',
                            server_is_public: false,
                            last_synced_metadata_hash: 'hash-a',
                            needs_setup_link_refresh: false,
                        },
                    ],
                },
            },
            {
                command: 'reanalyze_session',
                payload: { sessionId: 'session-a' },
            },
            {
                command: 'get_session_ai_analysis',
                payload: { sessionId: 'session-a' },
            },
            {
                command: 'retry_session_ai_analysis',
                payload: { sessionId: 'session-a' },
            },
        ]);
    });

    it('converts a local session to a canonical upsert request', async () => {
        const request = await service.sessionToUpsertRequest(
            makeLocalSession(),
            true,
        );

        expect(request.metadataHash).toBe(
            '90b5347d0a79d592e731f88f9f9eb07edf8683cbc9d23a205f59db92328c5f62',
        );
        expect(request.isPublic).toBeTrue();
        expect(request.id).toBe('00000000-0000-0000-0000-000000000001');
        expect(request.laps).toEqual([]);
    });

    it('forwards session AI analysis status events', async () => {
        let received: unknown;
        const unlisten = await service.listenToSessionAiAnalysisStatusChanges(
            (event) => (received = event),
        );

        await emit('session_ai_analysis_status_changed', {
            session_id: 'session-a',
            status: 'completed',
        });

        expect(received).toEqual({
            session_id: 'session-a',
            status: 'completed',
        });
        unlisten();
    });

    it('gets authenticated session manifests', () => {
        service.getManifests().subscribe();

        const request = httpTesting.expectOne(
            `${environment.apiBaseUrl}/sessions/me/manifest`,
        );
        expect(request.request.method).toBe('GET');
        expect(request.request.withCredentials).toBeTrue();

        request.flush([]);
    });

    it('sends exact bulk and single upsert request bodies with credentials', () => {
        const upsertRequest = makeUpsertRequest();

        service.syncSessions([upsertRequest]).subscribe();

        const syncRequest = httpTesting.expectOne(
            `${environment.apiBaseUrl}/sessions/sync`,
        );
        expect(syncRequest.request.method).toBe('POST');
        expect(syncRequest.request.body).toEqual([upsertRequest]);
        expect(syncRequest.request.withCredentials).toBeTrue();

        const wireSession = syncRequest.request.body[0] as Record<
            string,
            unknown
        >;
        const wireLap = upsertRequest.laps[0] as unknown as Record<
            string,
            unknown
        >;

        // ensure that local-only fields are not sent to the API
        expect(wireSession['userId']).toBeUndefined();
        expect(wireSession['user_id']).toBeUndefined();
        expect(wireSession['is_synced']).toBeUndefined();
        expect(wireSession['sync_excluded']).toBeUndefined();
        expect(wireSession['sync_owner_id']).toBeUndefined();
        expect(wireSession['server_is_public']).toBeUndefined();
        expect(wireSession['last_synced_metadata_hash']).toBeUndefined();
        expect(wireSession['needs_setup_link_refresh']).toBeUndefined();
        expect(wireSession['telemetry']).toBeUndefined();
        expect(wireSession['sessions']).toBeUndefined();
        expect(wireLap['sessionId']).toBeUndefined();
        expect(wireLap['telemetry']).toBeUndefined();

        syncRequest.flush({ results: [] });

        service.upsertSession(upsertRequest).subscribe();

        const singleRequest = httpTesting.expectOne(
            `${environment.apiBaseUrl}/sessions/upsert`,
        );
        expect(singleRequest.request.method).toBe('POST');
        expect(singleRequest.request.body).toEqual(upsertRequest);
        expect(singleRequest.request.withCredentials).toBeTrue();

        singleRequest.flush({ results: [] });
    });

    it('updates visibility for an encoded session ID with credentials', () => {
        service.updateRemoteVisibility('session/a', true).subscribe();

        const request = httpTesting.expectOne(
            `${environment.apiBaseUrl}/sessions/session%2Fa/visibility`,
        );
        expect(request.request.method).toBe('PATCH');
        expect(request.request.body).toEqual({ isPublic: true });
        expect(request.request.withCredentials).toBeTrue();

        request.flush({ id: 'session/a', isPublic: true });
    });

    it('deletes an encoded session ID with credentials', () => {
        service.deleteRemoteSession('session/a').subscribe();

        const request = httpTesting.expectOne(
            `${environment.apiBaseUrl}/sessions/session%2Fa`,
        );
        expect(request.request.method).toBe('DELETE');
        expect(request.request.withCredentials).toBeTrue();

        request.flush({
            results: [{ id: 'session/a', status: 'deleted' }],
        });
    });
});
