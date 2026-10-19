import { Lap } from '../interfaces/Lap';
import { Session } from '../interfaces/Session';
import {
    buildSessionCanonicalMetadata,
    buildSessionUpsertRequest,
    hashSessionCanonicalMetadata,
    normalizeSessionId,
    serializeSessionCanonicalMetadata,
    SessionValidationError,
} from './session-canonicalization';

const SESSION_ID = '00000000-0000-0000-0000-000000000001';
const GAME_ID = '00000000-0000-0000-0000-000000000002';
const TRACK_LAYOUT_ID = '00000000-0000-0000-0000-000000000003';
const LAP_ID = '00000000-0000-0000-0000-000000000004';
const SECOND_LAP_ID = '00000000-0000-0000-0000-000000000005';
const SETUP_ID = '00000000-0000-0000-0000-000000000006';
const EXTERNAL_LAP_ID = '00000000-0000-0000-0000-000000000007';

const REFERENCE_CANONICAL_JSON =
    '{"id":"00000000-0000-0000-0000-000000000001","gameId":"00000000-0000-0000-0000-000000000002","layoutId":"00000000-0000-0000-0000-000000000003","carId":"example_car","status":"completed","length":3600000,"sessionType":"practice","isOnline":false,"startedAt":"2026-10-12T16:00:00Z","endedAt":"2026-10-12T17:00:00Z","conditions":"dry","averageTemperature":24.5,"analysisStatus":"pending","analysisGeneratedAt":null,"referenceLapId":null,"analysisMetrics":[],"analysisFeedback":[],"laps":[]}';
const REFERENCE_HASH =
    '90b5347d0a79d592e731f88f9f9eb07edf8683cbc9d23a205f59db92328c5f62';

/**
 * Creates a new `Session` object with default values and optional overrides.
 */
function makeSession(overrides: Partial<Session> = {}): Session {
    return {
        id: SESSION_ID,
        user_id: 'local-user',
        game_id: GAME_ID,
        layout_id: TRACK_LAYOUT_ID,
        car_id: 'example_car',
        status: 'completed',
        length: 3600000,
        session_type: 'practice',
        is_online: false,
        started_at: '2026-10-12T16:00:00Z',
        ended_at: '2026-10-12T17:00:00Z',
        conditions: 'dry',
        average_temperature: 24.5,
        analysis_status: 'queued',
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
        ...overrides,
    };
}

/**
 * Creates a new `Lap` object with default values and optional overrides.
 */
function makeLap(overrides: Partial<Lap> = {}): Lap {
    return {
        id: LAP_ID,
        session_id: SESSION_ID,
        lap_number: 1,
        lap_time: 92340,
        sector1_time: 30120,
        sector2_time: 31040,
        sector3_time: 31180,
        is_valid: true,
        track_conditions: 'dry',
        weather: 'clear',
        air_temperature: 22.5,
        track_temperature: 31.2,
        grip_level: 'optimum',
        rubber_level: 0.8,
        wind_speed: 2.4,
        wind_direction: 'NW',
        ...overrides,
    };
}

/**
 * Creates a new `Session` object populated with laps, analysis metrics and analysis feedback.
 */
function makePopulatedSession(): Session {
    const compactSessionId = SESSION_ID.replaceAll('-', '').toUpperCase();

    return makeSession({
        id: compactSessionId,
        game_id: GAME_ID.toUpperCase(),
        layout_id: TRACK_LAYOUT_ID.replaceAll('-', '').toUpperCase(),
        started_at: '2026-10-12T18:00:00+02:00',
        ended_at: '2026-10-12T17:00:00.1209Z',
        analysis_status: 'completed',
        analysis_generated_at: '2026-10-12T17:01:00.0019+00:00',
        reference_lap_id: SECOND_LAP_ID.replaceAll('-', '').toUpperCase(),
        analysis_metrics: [
            {
                metrics_type: 'first',
                value: 92,
                confidence: 0.9,
                sample_count: 3,
            },
            {
                metrics_type: 'second',
                value: 75,
                raw_value: 74.5,
                unit: '',
                confidence: 0.8,
                sample_count: 2,
            },
        ],
        analysis_feedback: [
            {
                feedback_type: 'first',
                message: 'Keep going',
                confidence: 0.9,
                supporting_lap_ids: [
                    EXTERNAL_LAP_ID.replaceAll('-', '').toUpperCase(),
                    LAP_ID.toUpperCase(),
                ],
            },
            {
                feedback_type: 'second',
                message: 'Brake earlier',
                corner: 3,
                severity: '',
                confidence: 0.8,
                estimated_time_loss: 120,
                evidence: '',
                supporting_lap_ids: [],
                track_position_start: 0.2,
                track_position_end: 0.3,
            },
        ],
        laps: [
            makeLap({
                id: '00000000-0000-0000-0000-000000000020',
                session_id: compactSessionId,
                lap_number: 2,
            }),
            makeLap({
                id: SECOND_LAP_ID.toUpperCase(),
                session_id: compactSessionId,
                lap_number: 1,
                setup_id: SETUP_ID.replaceAll('-', '').toUpperCase(),
            }),
            makeLap({
                id: LAP_ID.replaceAll('-', '').toUpperCase(),
                session_id: compactSessionId,
                lap_number: 1,
            }),
        ],
    });
}

/**
 * Expects a validation error to be thrown when building the canonical metadata for a session.
 *
 * @param session The session object to validate.
 * @param field The field expected to cause the validation error.
 */
function expectValidationError(session: Session, field: string): void {
    try {
        buildSessionCanonicalMetadata(session);
        fail(`Expected validation to fail for ${field}`);
    } catch (error) {
        expect(error).toEqual(jasmine.any(SessionValidationError));
        expect((error as SessionValidationError).field).toBe(field);
    }
}

describe('session canonicalization', () => {
    it('normalizes standalone session IDs without requiring a session snapshot', () => {
        expect(
            normalizeSessionId(SESSION_ID.replaceAll('-', '').toUpperCase()),
        ).toBe(SESSION_ID);
        expect(() => normalizeSessionId(`{${SESSION_ID}}`)).toThrowError(
            SessionValidationError,
            'id: must be a valid UUID',
        );
    });

    it('matches the reference canonical JSON and SHA-256 fixture', async () => {
        const canonical = buildSessionCanonicalMetadata(
            makeSession({ analysis_status: 'pending' as never }),
        );

        expect(serializeSessionCanonicalMetadata(canonical)).toBe(
            REFERENCE_CANONICAL_JSON,
        );
        expect(await hashSessionCanonicalMetadata(canonical)).toBe(
            REFERENCE_HASH,
        );
    });

    it('normalizes a complete session without mutating or leaking local data', () => {
        const session = makePopulatedSession() as Session & {
            telemetry?: unknown[];
            unknown?: string;
        };
        session.telemetry = [{ speed: 100 }];
        session.unknown = 'not-for-the-api';
        (session.laps[0] as Lap & { telemetry?: unknown[] }).telemetry = [
            { speed: 100 },
        ];
        const originalLapOrder = session.laps.map((lap) => lap.id);

        const canonical = buildSessionCanonicalMetadata(session);
        const serialized = serializeSessionCanonicalMetadata(canonical);

        expect(Object.keys(canonical)).toEqual([
            'id',
            'gameId',
            'layoutId',
            'carId',
            'status',
            'length',
            'sessionType',
            'isOnline',
            'startedAt',
            'endedAt',
            'conditions',
            'averageTemperature',
            'analysisStatus',
            'analysisGeneratedAt',
            'referenceLapId',
            'analysisMetrics',
            'analysisFeedback',
            'laps',
        ]);
        expect(Object.keys(canonical.analysisMetrics[0])).toEqual([
            'metrics_type',
            'value',
            'raw_value',
            'unit',
            'confidence',
            'sample_count',
        ]);
        expect(Object.keys(canonical.analysisFeedback[0])).toEqual([
            'feedback_type',
            'message',
            'corner',
            'severity',
            'confidence',
            'estimated_time_loss',
            'evidence',
            'supporting_lap_ids',
            'track_position_start',
            'track_position_end',
        ]);
        expect(Object.keys(canonical.laps[0])).toEqual([
            'id',
            'lapNumber',
            'lapTime',
            'sector1Time',
            'sector2Time',
            'sector3Time',
            'isValid',
            'setupId',
            'trackConditions',
            'weather',
            'airTemperature',
            'trackTemperature',
            'gripLevel',
            'rubberLevel',
            'windSpeed',
            'windDirection',
        ]);

        expect(canonical.id).toBe(SESSION_ID);
        expect(canonical.gameId).toBe(GAME_ID);
        expect(canonical.layoutId).toBe(TRACK_LAYOUT_ID);
        expect(canonical.startedAt).toBe('2026-10-12T16:00:00Z');
        expect(canonical.endedAt).toBe('2026-10-12T17:00:00.120Z');
        expect(canonical.analysisGeneratedAt).toBe('2026-10-12T17:01:00.001Z');
        expect(canonical.referenceLapId).toBe(SECOND_LAP_ID);
        expect(canonical.laps.map((lap) => lap.id)).toEqual([
            LAP_ID,
            SECOND_LAP_ID,
            '00000000-0000-0000-0000-000000000020',
        ]);
        expect(canonical.laps[0].setupId).toBeNull();
        expect(canonical.laps[1].setupId).toBe(SETUP_ID);
        expect(
            canonical.analysisMetrics.map((metric) => metric.metrics_type),
        ).toEqual(['first', 'second']);
        expect(canonical.analysisMetrics[0].raw_value).toBeNull();
        expect(canonical.analysisMetrics[0].unit).toBeNull();
        expect(canonical.analysisMetrics[1].unit).toBe('');
        expect(
            canonical.analysisFeedback.map(
                (feedback) => feedback.feedback_type,
            ),
        ).toEqual(['first', 'second']);
        expect(canonical.analysisFeedback[0].supporting_lap_ids).toEqual([
            EXTERNAL_LAP_ID,
            LAP_ID,
        ]);
        expect(canonical.analysisFeedback[0].corner).toBeNull();
        expect(canonical.analysisFeedback[0].severity).toBeNull();
        expect(canonical.analysisFeedback[0].estimated_time_loss).toBeNull();
        expect(canonical.analysisFeedback[0].evidence).toBeNull();
        expect(canonical.analysisFeedback[0].track_position_start).toBeNull();
        expect(canonical.analysisFeedback[0].track_position_end).toBeNull();
        expect(canonical.analysisFeedback[1].severity).toBe('');
        expect(session.laps.map((lap) => lap.id)).toEqual(originalLapOrder);

        for (const field of [
            'user_id',
            'is_synced',
            'sync_excluded',
            'sync_owner_id',
            'server_is_public',
            'last_synced_metadata_hash',
            'needs_setup_link_refresh',
            'session_id',
            'telemetry',
            'unknown',
        ]) {
            expect(serialized).not.toContain(`"${field}"`);
        }
    });

    it('excludes visibility from the hash and hashes canonical changes', async () => {
        const session = makeSession({ laps: [makeLap()] });
        const privateRequest = await buildSessionUpsertRequest(session, false);
        const publicRequest = await buildSessionUpsertRequest(session, true);
        const changedRequest = await buildSessionUpsertRequest(
            makeSession({
                conditions: 'wet',
                laps: [makeLap()],
            }),
            false,
        );
        const setupRequest = await buildSessionUpsertRequest(
            makeSession({
                laps: [makeLap({ setup_id: SETUP_ID })],
            }),
            false,
        );
        const analysisRequest = await buildSessionUpsertRequest(
            makeSession({
                analysis_metrics: [
                    {
                        metrics_type: 'consistency',
                        value: 90,
                        confidence: 1,
                        sample_count: 2,
                    },
                ],
                laps: [makeLap()],
            }),
            false,
        );
        const lapRequest = await buildSessionUpsertRequest(
            makeSession({
                laps: [makeLap({ lap_time: 92_341 })],
            }),
            false,
        );
        const {
            metadataHash: ignoredHash,
            isPublic: ignoredVisibility,
            ...requestMetadata
        } = privateRequest;

        expect(privateRequest.metadataHash).toMatch(/^[0-9a-f]{64}$/);
        expect(publicRequest.metadataHash).toBe(privateRequest.metadataHash);
        expect(publicRequest.isPublic).toBeTrue();
        expect(changedRequest.metadataHash).not.toBe(
            privateRequest.metadataHash,
        );
        expect(setupRequest.metadataHash).not.toBe(privateRequest.metadataHash);
        expect(analysisRequest.metadataHash).not.toBe(
            privateRequest.metadataHash,
        );
        expect(lapRequest.metadataHash).not.toBe(privateRequest.metadataHash);
        expect(JSON.stringify(requestMetadata)).toBe(
            serializeSessionCanonicalMetadata(
                buildSessionCanonicalMetadata(session),
            ),
        );
        expect(ignoredHash).toBe(privateRequest.metadataHash);
        expect(ignoredVisibility).toBeFalse();
    });

    it('rejects malformed UUID fields with stable field paths', () => {
        const cases: Array<{
            field: string;
            mutate: (session: Session) => void;
        }> = [
            {
                field: 'id',
                mutate: (session) => (session.id = `{${SESSION_ID}}`),
            },
            {
                field: 'gameId',
                mutate: (session) => (session.game_id = ` ${GAME_ID}`),
            },
            {
                field: 'layoutId',
                mutate: (session) => (session.layout_id = 'not-a-uuid'),
            },
            {
                field: 'laps[0].id',
                mutate: (session) => (session.laps[0].id = 'invalid'),
            },
            {
                field: 'laps[0].setup_id',
                mutate: (session) => (session.laps[0].setup_id = ''),
            },
            {
                field: 'referenceLapId',
                mutate: (session) => (session.reference_lap_id = 'invalid'),
            },
            {
                field: 'analysisFeedback[0].supporting_lap_ids[0]',
                mutate: (session) =>
                    (session.analysis_feedback[0].supporting_lap_ids[0] =
                        'urn:uuid:' + EXTERNAL_LAP_ID),
            },
        ];

        for (const testCase of cases) {
            const session = makeSession({
                reference_lap_id: LAP_ID,
                laps: [makeLap()],
                analysis_feedback: [
                    {
                        feedback_type: 'tip',
                        message: 'Message',
                        confidence: 1,
                        supporting_lap_ids: [EXTERNAL_LAP_ID],
                    },
                ],
            });
            testCase.mutate(session);
            expectValidationError(session, testCase.field);
        }
    });

    it('rejects invalid RFC 3339 timestamps and normalizes valid offsets', () => {
        for (const timestamp of [
            '2026-10-12 16:00:00Z',
            '2026-10-12T16:00:00',
            '2026-02-30T16:00:00Z',
            '2026-10-12T24:00:00Z',
            '2026-10-12T16:00:60Z',
            '2026-10-12T16:00:00+24:00',
        ]) {
            expectValidationError(
                makeSession({ started_at: timestamp }),
                'startedAt',
            );
        }

        const canonical = buildSessionCanonicalMetadata(
            makeSession({
                started_at: '2026-10-12T08:00:00.250-08:00',
                ended_at: '2026-10-12T17:00:00+00:00',
            }),
        );

        expect(canonical.startedAt).toBe('2026-10-12T16:00:00.250Z');
        expect(canonical.endedAt).toBe('2026-10-12T17:00:00Z');
    });

    it('validates lap ownership, uniqueness and references', () => {
        expectValidationError(
            makeSession({
                laps: [makeLap({ session_id: GAME_ID })],
            }),
            'laps[0].session_id',
        );
        expectValidationError(
            makeSession({
                laps: [
                    makeLap(),
                    makeLap({ id: LAP_ID.replaceAll('-', '').toUpperCase() }),
                ],
            }),
            'laps[1].id',
        );
        expectValidationError(
            makeSession({
                reference_lap_id: SECOND_LAP_ID,
                laps: [makeLap()],
            }),
            'referenceLapId',
        );
    });

    it('accepts unknown setup and supporting lap UUIDs', () => {
        const canonical = buildSessionCanonicalMetadata(
            makeSession({
                laps: [makeLap({ setup_id: SETUP_ID })],
                analysis_feedback: [
                    {
                        feedback_type: 'tip',
                        message: 'Message',
                        confidence: 1,
                        supporting_lap_ids: [EXTERNAL_LAP_ID],
                    },
                ],
            }),
        );

        expect(canonical.laps[0].setupId).toBe(SETUP_ID);
        expect(canonical.analysisFeedback[0].supporting_lap_ids).toEqual([
            EXTERNAL_LAP_ID,
        ]);
    });

    it('rejects invalid integer and finite-number fields', () => {
        const cases: Array<{
            field: string;
            mutate: (session: Session) => void;
        }> = [
            {
                field: 'length',
                mutate: (session) => (session.length = 1.5),
            },
            {
                field: 'length',
                mutate: (session) =>
                    (session.length = Number.MAX_SAFE_INTEGER + 1),
            },
            {
                field: 'averageTemperature',
                mutate: (session) =>
                    (session.average_temperature = Number.POSITIVE_INFINITY),
            },
            {
                field: 'analysisMetrics[0].value',
                mutate: (session) => (session.analysis_metrics[0].value = 1.5),
            },
            {
                field: 'analysisMetrics[0].raw_value',
                mutate: (session) =>
                    (session.analysis_metrics[0].raw_value = Number.NaN),
            },
            {
                field: 'analysisFeedback[0].corner',
                mutate: (session) =>
                    (session.analysis_feedback[0].corner = 2147483648),
            },
            {
                field: 'analysisFeedback[0].confidence',
                mutate: (session) =>
                    (session.analysis_feedback[0].confidence = Number.NaN),
            },
            {
                field: 'laps[0].lap_number',
                mutate: (session) => (session.laps[0].lap_number = 2147483648),
            },
            {
                field: 'laps[0].lap_time',
                mutate: (session) =>
                    (session.laps[0].lap_time = Number.MAX_SAFE_INTEGER + 1),
            },
            {
                field: 'laps[0].air_temperature',
                mutate: (session) =>
                    (session.laps[0].air_temperature =
                        Number.NEGATIVE_INFINITY),
            },
        ];

        for (const testCase of cases) {
            const session = makeSession({
                analysis_metrics: [
                    {
                        metrics_type: 'metric',
                        value: 50,
                        raw_value: 1,
                        confidence: 1,
                        sample_count: 1,
                    },
                ],
                analysis_feedback: [
                    {
                        feedback_type: 'tip',
                        message: 'Message',
                        corner: 1,
                        confidence: 1,
                        supporting_lap_ids: [],
                    },
                ],
                laps: [makeLap()],
            });
            testCase.mutate(session);
            expectValidationError(session, testCase.field);
        }
    });

    it('rejects invalid visibility before hashing the request', async () => {
        try {
            await buildSessionUpsertRequest(
                makeSession(),
                'public' as unknown as boolean,
            );
            fail('Expected visibility validation to fail');
        } catch (error) {
            expect(error).toEqual(jasmine.any(SessionValidationError));
            expect((error as SessionValidationError).field).toBe('isPublic');
        }
    });
});
