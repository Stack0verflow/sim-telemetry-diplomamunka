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

    it('maps session, origin and network failures to actionable messages', () => {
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

        expect(unauthenticated.kind).toBe('unauthenticated');
        expect(unauthenticated.userMessage).toBe(
            'Your session has expired. Please log in again.',
        );
        expect(origin.kind).toBe('server_configuration');
        expect(origin.userMessage).toBe(
            "Setup synchronization is blocked by the server configuration because this application's origin is not allowed.",
        );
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
});
