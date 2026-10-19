import { HttpErrorResponse } from '@angular/common/http';
import { createApiFailureLog, normalizeApiError } from './api-error';

describe('API error utilities', () => {
    it('normalizes API envelopes and validation fields', () => {
        const failure = normalizeApiError(
            new HttpErrorResponse({
                status: 400,
                error: {
                    error: {
                        code: 'VALIDATION_ERROR',
                        message: 'Setup ID is invalid',
                        field: 'setupId',
                    },
                },
            }),
            'Fallback',
        );

        expect(failure).toEqual({
            kind: 'api',
            status: 400,
            code: 'VALIDATION_ERROR',
            field: 'setupId',
            message: 'Setup ID is invalid',
            userMessage: 'Setup ID is invalid',
        });
    });

    it('maps session, origin, conflict and network failures to actionable messages', () => {
        const unauthenticated = normalizeApiError(
            new HttpErrorResponse({
                status: 401,
                error: {
                    error: {
                        code: 'UNAUTHENTICATED',
                        message: 'Authentication required',
                    },
                },
            }),
            'Fallback',
        );
        const origin = normalizeApiError(
            new HttpErrorResponse({
                status: 403,
                error: {
                    error: {
                        code: 'ORIGIN_NOT_ALLOWED',
                        message: 'Origin not allowed',
                    },
                },
            }),
            'Fallback',
        );
        const network = normalizeApiError(
            new HttpErrorResponse({ status: 0 }),
            'Fallback',
        );
        const conflict = normalizeApiError(
            new HttpErrorResponse({
                status: 404,
                error: {
                    error: {
                        code: 'SESSION_NOT_FOUND',
                        message: 'Session not found',
                    },
                },
            }),
            'Fallback',
        );

        expect(unauthenticated.kind).toBe('unauthenticated');
        expect(unauthenticated.userMessage).toBe(
            'Your session has expired. Please log in again.',
        );
        expect(origin.kind).toBe('server_configuration');
        expect(origin.userMessage).toBe(
            "Cloud synchronization is blocked by the server configuration because this application's origin is not allowed.",
        );
        expect(conflict).toEqual({
            kind: 'conflict',
            status: 404,
            code: 'SESSION_NOT_FOUND',
            field: null,
            message: 'Session not found',
            userMessage:
                'The remote session is missing or unavailable to the current account. Refresh and try again.',
        });
        expect(network.kind).toBe('network');
        expect(network.userMessage).toBe(
            'Unable to reach the server. Check your internet connection.',
        );
    });

    it('preserves ordinary errors and applies fallbacks to unknown values', () => {
        expect(
            normalizeApiError(new Error('Local failure'), 'Fallback'),
        ).toEqual({
            kind: 'application',
            status: null,
            code: null,
            field: null,
            message: 'Local failure',
            userMessage: 'Local failure',
        });
        expect(
            normalizeApiError({ unexpected: true }, 'Fallback').message,
        ).toBe('Fallback');
    });

    it('creates structured logs without the presentation-only message', () => {
        const failure = normalizeApiError('Failed', 'Fallback');

        expect(
            createApiFailureLog(
                'setup_synchronization_failed',
                'startup',
                failure,
            ),
        ).toEqual({
            event: 'setup_synchronization_failed',
            trigger: 'startup',
            kind: 'application',
            status: null,
            code: null,
            field: null,
            message: 'Failed',
        });
    });

    it('includes validation fields in structured logs', () => {
        const failure = normalizeApiError(
            new HttpErrorResponse({
                status: 400,
                error: {
                    error: {
                        code: 'VALIDATION_ERROR',
                        message: 'Supporting lap is invalid',
                        field: 'supporting_lap_ids',
                    },
                },
            }),
            'Fallback',
        );

        expect(
            createApiFailureLog(
                'session_synchronization_failed',
                'session-card',
                failure,
            ),
        ).toEqual(
            jasmine.objectContaining({
                kind: 'api',
                status: 400,
                code: 'VALIDATION_ERROR',
                field: 'supporting_lap_ids',
            }),
        );
    });
});
