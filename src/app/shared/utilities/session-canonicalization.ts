import { Session } from '../interfaces/Session';
import {
    SessionApiAnalysisFeedback,
    SessionApiAnalysisMetric,
    SessionApiLap,
    SessionCanonicalMetadata,
    SessionUpsertRequest,
} from '../interfaces/SessionApi';

// UUIDs should be either in compact form (32 hexadecimal characters) or hyphenated form (8-4-4-4-12 hexadecimal characters)
const UUID_COMPACT_PATTERN = /^[0-9a-f]{32}$/i;
const UUID_HYPHENATED_PATTERN =
    /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

// date-time fields should be in RFC 3339 format (e.g., 2026-10-12T16:00:00Z)
const RFC_3339_PATTERN =
    /^(\d{4})-(\d{2})-(\d{2})[Tt](\d{2}):(\d{2}):(\d{2})(?:\.(\d+))?(Z|z|([+-])(\d{2}):(\d{2}))$/;

// 32-bit signed integer range constants
const INT_32_MIN = -2147483648;
const INT_32_MAX = 2147483647;

/**
 * Reports a local session field that cannot be represented by the session API.
 */
export class SessionValidationError extends Error {
    constructor(
        public readonly field: string,
        message: string,
    ) {
        super(`${field}: ${message}`);
        this.name = 'SessionValidationError';
    }
}

/**
 * Normalizes a local session ID.
 *
 * @param value The session ID to normalize.
 * @returns The lowercase, hyphenated UUID.
 */
export function normalizeSessionId(value: unknown): string {
    return normalizeUuid(value, 'id');
}

/**
 * Converts a local session object to the normalized metadata used for hashing.
 *
 * @param session The local session object to be converted.
 * @returns The `SessionCanonicalMetadata` object suitable for hashing.
 */
export function buildSessionCanonicalMetadata(
    session: Session,
): SessionCanonicalMetadata {
    const id = normalizeSessionId(session.id);

    if (!Array.isArray(session.laps)) {
        throw new SessionValidationError('laps', 'must be an array');
    }

    const laps = session.laps.map((lap, index) => {
        const path = `laps[${index}]`;
        const lapSessionId = normalizeUuid(
            lap.session_id,
            `${path}.session_id`,
        );

        if (lapSessionId !== id) {
            throw new SessionValidationError(
                `${path}.session_id`,
                'must match the containing session ID',
            );
        }

        return {
            id: normalizeUuid(lap.id, `${path}.id`),
            lapNumber: integerInRange(
                lap.lap_number,
                `${path}.lap_number`,
                INT_32_MIN,
                INT_32_MAX,
            ),
            lapTime: safeInteger(lap.lap_time, `${path}.lap_time`),
            sector1Time: safeInteger(lap.sector1_time, `${path}.sector1_time`),
            sector2Time: safeInteger(lap.sector2_time, `${path}.sector2_time`),
            sector3Time: safeInteger(lap.sector3_time, `${path}.sector3_time`),
            isValid: booleanValue(lap.is_valid, `${path}.is_valid`),
            setupId: optionalUuid(lap.setup_id, `${path}.setup_id`),
            trackConditions: stringValue(
                lap.track_conditions,
                `${path}.track_conditions`,
            ),
            weather: stringValue(lap.weather, `${path}.weather`),
            airTemperature: finiteNumber(
                lap.air_temperature,
                `${path}.air_temperature`,
            ),
            trackTemperature: finiteNumber(
                lap.track_temperature,
                `${path}.track_temperature`,
            ),
            gripLevel: stringValue(lap.grip_level, `${path}.grip_level`),
            rubberLevel: finiteNumber(lap.rubber_level, `${path}.rubber_level`),
            windSpeed: finiteNumber(lap.wind_speed, `${path}.wind_speed`),
            windDirection: stringValue(
                lap.wind_direction,
                `${path}.wind_direction`,
            ),
        } satisfies SessionApiLap;
    });

    const lapIds = new Set<string>();
    for (const [index, lap] of laps.entries()) {
        if (lapIds.has(lap.id)) {
            throw new SessionValidationError(
                `laps[${index}].id`,
                'must be unique within the session',
            );
        }

        lapIds.add(lap.id);
    }

    // sort laps by lap number in ascending order,
    // and by ID lexicographically if lap numbers are equal
    laps.sort(
        (left, right) =>
            left.lapNumber - right.lapNumber ||
            compareStrings(left.id, right.id),
    );

    const referenceLapId = optionalUuid(
        session.reference_lap_id,
        'referenceLapId',
    );

    if (referenceLapId !== null && !lapIds.has(referenceLapId)) {
        throw new SessionValidationError(
            'referenceLapId',
            'must identify a lap in the session',
        );
    }

    return {
        id,
        gameId: normalizeUuid(session.game_id, 'gameId'),
        layoutId: normalizeUuid(session.layout_id, 'layoutId'),
        carId: stringValue(session.car_id, 'carId'),
        status: stringValue(session.status, 'status'),
        length: safeInteger(session.length, 'length'),
        sessionType: stringValue(session.session_type, 'sessionType'),
        isOnline: booleanValue(session.is_online, 'isOnline'),
        startedAt: normalizeTimestamp(session.started_at, 'startedAt'),
        endedAt: normalizeTimestamp(session.ended_at, 'endedAt'),
        conditions: stringValue(session.conditions, 'conditions'),
        averageTemperature: finiteNumber(
            session.average_temperature,
            'averageTemperature',
        ),
        analysisStatus: stringValue(session.analysis_status, 'analysisStatus'),
        analysisGeneratedAt: optionalTimestamp(
            session.analysis_generated_at,
            'analysisGeneratedAt',
        ),
        referenceLapId,
        analysisMetrics: mapAnalysisMetrics(session),
        analysisFeedback: mapAnalysisFeedback(session),
        laps,
    };
}

/**
 * Serializes a `SessionCanonicalMetadata` object to a JSON string
 * while keeping the field order intact.
 */
export function serializeSessionCanonicalMetadata(
    metadata: SessionCanonicalMetadata,
): string {
    return JSON.stringify(metadata);
}

/**
 * Calculates the lowercase SHA-256 hash of the canonical session metadata.
 *
 * @param metadata The `SessionCanonicalMetadata` object to hash.
 * @returns A promise that resolves to the lowercase SHA-256 hash as a hexadecimal string.
 */
export async function hashSessionCanonicalMetadata(
    metadata: SessionCanonicalMetadata,
): Promise<string> {
    if (globalThis.crypto?.subtle === undefined) {
        throw new Error('Web Crypto SHA-256 is unavailable');
    }

    const bytes = new TextEncoder().encode(
        serializeSessionCanonicalMetadata(metadata),
    );
    const digest = await globalThis.crypto.subtle.digest('SHA-256', bytes);

    return Array.from(new Uint8Array(digest), (byte) =>
        byte.toString(16).padStart(2, '0'),
    ).join('');
}

/**
 * Builds a `SessionUpsertRequest` from a `Session` object
 * by normalizing its canonical metadata and computing the metadata hash.
 *
 * @param session The `Session` object to be converted into an upsert request.
 * @param isPublic Whether the session should be public or not.
 * @returns A promise that resolves to a `SessionUpsertRequest` object.
 */
export async function buildSessionUpsertRequest(
    session: Session,
    isPublic: boolean,
): Promise<SessionUpsertRequest> {
    const normalizedVisibility = booleanValue(isPublic, 'isPublic');
    const canonicalMetadata = buildSessionCanonicalMetadata(session);
    const metadataHash = await hashSessionCanonicalMetadata(canonicalMetadata);

    return {
        ...canonicalMetadata,
        metadataHash,
        isPublic: normalizedVisibility,
    };
}

/**
 * Maps the analysis metrics from a session to their canonical API representation.
 *
 * @param session The session object containing analysis metrics.
 * @returns An array of standardized analysis metric objects suitable for the API.
 */
function mapAnalysisMetrics(session: Session): SessionApiAnalysisMetric[] {
    if (!Array.isArray(session.analysis_metrics)) {
        throw new SessionValidationError('analysisMetrics', 'must be an array');
    }

    return session.analysis_metrics.map((metric, index) => {
        const path = `analysisMetrics[${index}]`;

        return {
            metrics_type: stringValue(
                metric.metrics_type,
                `${path}.metrics_type`,
            ),
            value: integerInRange(
                metric.value,
                `${path}.value`,
                INT_32_MIN,
                INT_32_MAX,
            ),
            raw_value: optionalFiniteNumber(
                metric.raw_value,
                `${path}.raw_value`,
            ),
            unit: optionalString(metric.unit, `${path}.unit`),
            confidence: finiteNumber(metric.confidence, `${path}.confidence`),
            sample_count: integerInRange(
                metric.sample_count,
                `${path}.sample_count`,
                INT_32_MIN,
                INT_32_MAX,
            ),
        };
    });
}

/**
 * Maps the analysis feedback from a session to their canonical API representation.
 *
 * @param session The session object containing analysis feedback.
 * @returns An array of standardized analysis feedback objects suitable for the API.
 */
function mapAnalysisFeedback(session: Session): SessionApiAnalysisFeedback[] {
    if (!Array.isArray(session.analysis_feedback)) {
        throw new SessionValidationError(
            'analysisFeedback',
            'must be an array',
        );
    }

    return session.analysis_feedback.map((feedback, index) => {
        const path = `analysisFeedback[${index}]`;

        if (!Array.isArray(feedback.supporting_lap_ids)) {
            throw new SessionValidationError(
                `${path}.supporting_lap_ids`,
                'must be an array',
            );
        }

        return {
            feedback_type: stringValue(
                feedback.feedback_type,
                `${path}.feedback_type`,
            ),
            message: stringValue(feedback.message, `${path}.message`),
            corner: optionalIntegerInRange(
                feedback.corner,
                `${path}.corner`,
                INT_32_MIN,
                INT_32_MAX,
            ),
            severity: optionalString(feedback.severity, `${path}.severity`),
            confidence: finiteNumber(feedback.confidence, `${path}.confidence`),
            estimated_time_loss: optionalIntegerInRange(
                feedback.estimated_time_loss,
                `${path}.estimated_time_loss`,
                INT_32_MIN,
                INT_32_MAX,
            ),
            evidence: optionalString(feedback.evidence, `${path}.evidence`),
            supporting_lap_ids: feedback.supporting_lap_ids.map(
                (lapId, supportingIndex) =>
                    normalizeUuid(
                        lapId,
                        `${path}.supporting_lap_ids[${supportingIndex}]`,
                    ),
            ),
            track_position_start: optionalFiniteNumber(
                feedback.track_position_start,
                `${path}.track_position_start`,
            ),
            track_position_end: optionalFiniteNumber(
                feedback.track_position_end,
                `${path}.track_position_end`,
            ),
        };
    });
}

/**
 * Normalizes a UUID string to the standard hyphenated format.
 *
 * @param value The value to normalize as a UUID.
 * @param field The name of the field being validated.
 * @returns The normalized UUID string.
 */
function normalizeUuid(value: unknown, field: string): string {
    if (typeof value !== 'string') {
        throw new SessionValidationError(field, 'must be a UUID string');
    }

    // if the value is already a hyphenated UUID in the correct format,
    // we can return it directly in lowercase
    if (UUID_HYPHENATED_PATTERN.test(value)) {
        return value.toLowerCase();
    }

    let compact: string;
    if (UUID_COMPACT_PATTERN.test(value)) {
        compact = value.toLowerCase();
    } else {
        throw new SessionValidationError(field, 'must be a valid UUID');
    }

    return [
        compact.slice(0, 8),
        compact.slice(8, 12),
        compact.slice(12, 16),
        compact.slice(16, 20),
        compact.slice(20),
    ].join('-');
}

/**
 * Normalizes a UUID string to the standard hyphenated format if it is not null or undefined.
 *
 * @param value The value to normalize as a UUID.
 * @param field The name of the field being validated.
 * @returns The normalized UUID string, or null if the input was null or undefined.
 */
function optionalUuid(value: unknown, field: string): string | null {
    return value === null || value === undefined
        ? null
        : normalizeUuid(value, field);
}

/**
 * Normalizes an RFC 3339 timestamp with an explicit timezone and standardizes it to UTC.
 *
 * @param value The value to normalize as a timestamp.
 * @param field The name of the field being validated.
 * @returns The normalized timestamp string.
 */
function normalizeTimestamp(value: unknown, field: string): string {
    if (typeof value !== 'string') {
        throw new SessionValidationError(
            field,
            'must be an RFC 3339 timestamp',
        );
    }

    const match = RFC_3339_PATTERN.exec(value);

    if (match === null) {
        throw new SessionValidationError(
            field,
            'must be an RFC 3339 timestamp with a timezone',
        );
    }

    const year = Number(match[1]);
    const month = Number(match[2]);
    const day = Number(match[3]);
    const hour = Number(match[4]);
    const minute = Number(match[5]);
    const second = Number(match[6]);
    const offsetHour = match[10] === undefined ? 0 : Number(match[10]);
    const offsetMinute = match[11] === undefined ? 0 : Number(match[11]);

    if (
        month < 1 ||
        month > 12 ||
        day < 1 ||
        day > daysInMonth(year, month) ||
        hour > 23 ||
        minute > 59 ||
        second > 59 ||
        offsetHour > 23 ||
        offsetMinute > 59
    ) {
        throw new SessionValidationError(field, 'must be a valid timestamp');
    }

    const timestamp = new Date(value.replace('t', 'T').replace(/z$/, 'Z'));

    if (Number.isNaN(timestamp.getTime())) {
        throw new SessionValidationError(field, 'must be a valid timestamp');
    }

    const normalized = timestamp.toISOString().replace('.000Z', 'Z');

    if (!/^\d{4}-/.test(normalized)) {
        throw new SessionValidationError(
            field,
            'must normalize to a four-digit UTC year',
        );
    }

    return normalized;
}

/**
 * Returns the timestamp if it is a valid RFC 3339 timestamp,
 * or null if the value is null or undefined.
 */
function optionalTimestamp(value: unknown, field: string): string | null {
    return value === null || value === undefined
        ? null
        : normalizeTimestamp(value, field);
}

/**
 * Returns the number of days in the specified month of the specified year.
 */
function daysInMonth(year: number, month: number): number {
    if (month === 2) {
        const isLeapYear =
            year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
        return isLeapYear ? 29 : 28;
    }

    return [4, 6, 9, 11].includes(month) ? 30 : 31;
}

/**
 * Returns the value if it is a finite number, or throws a `SessionValidationError` otherwise.
 */
function finiteNumber(value: unknown, field: string): number {
    if (typeof value !== 'number' || !Number.isFinite(value)) {
        throw new SessionValidationError(field, 'must be a finite number');
    }

    return value;
}

/**
 * Returns the value if it is a finite number, or null if the value is null or undefined.
 */
function optionalFiniteNumber(value: unknown, field: string): number | null {
    return value === null || value === undefined
        ? null
        : finiteNumber(value, field);
}

/**
 * Returns the value if it is a safe integer, or throws a `SessionValidationError` otherwise.
 * Safe integer is an integer that can be exactly represented as an IEEE-754 double precision number.
 */
function safeInteger(value: unknown, field: string): number {
    if (typeof value !== 'number' || !Number.isSafeInteger(value)) {
        throw new SessionValidationError(field, 'must be a safe integer');
    }

    return value;
}

/**
 * Returns the value if it is an integer within the specified range,
 * or throws a `SessionValidationError` otherwise.
 */
function integerInRange(
    value: unknown,
    field: string,
    min: number,
    max: number,
): number {
    if (
        typeof value !== 'number' ||
        !Number.isInteger(value) ||
        value < min ||
        value > max
    ) {
        throw new SessionValidationError(
            field,
            `must be an integer from ${min} to ${max}`,
        );
    }

    return value;
}

/**
 * Returns the value if it is an integer within the specified range,
 * or null if the value is null or undefined.
 */
function optionalIntegerInRange(
    value: unknown,
    field: string,
    min: number,
    max: number,
): number | null {
    return value === null || value === undefined
        ? null
        : integerInRange(value, field, min, max);
}

/**
 * Returns the value if it is a string, or throws a `SessionValidationError` otherwise.
 */
function stringValue(value: unknown, field: string): string {
    if (typeof value !== 'string') {
        throw new SessionValidationError(field, 'must be a string');
    }

    return value;
}

/**
 * Returns the value if it is a string, or null if the value is null or undefined.
 */
function optionalString(value: unknown, field: string): string | null {
    return value === null || value === undefined
        ? null
        : stringValue(value, field);
}

/**
 * Returns the value if it is a boolean, or throws a `SessionValidationError` otherwise.
 */
function booleanValue(value: unknown, field: string): boolean {
    if (typeof value !== 'boolean') {
        throw new SessionValidationError(field, 'must be a boolean');
    }

    return value;
}

/**
 * Compares two strings lexicographically.
 */
function compareStrings(left: string, right: string): number {
    if (left < right) {
        return -1;
    }

    return left > right ? 1 : 0;
}
