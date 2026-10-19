import { HttpErrorResponse } from '@angular/common/http';
import { ApiError, ApiFailureDetails, ApiFailureLog } from '../interfaces/Api';

const SESSION_EXPIRED_MESSAGE =
    'Your session has expired. Please log in again.';
const ORIGIN_NOT_ALLOWED_MESSAGE =
    "Cloud synchronization is blocked by the server configuration because this application's origin is not allowed.";
const SESSION_CONFLICT_MESSAGE =
    'The remote session is missing or unavailable to the current account. Refresh and try again.';
const NETWORK_ERROR_MESSAGE =
    'Unable to reach the server. Check your internet connection.';

/**
 * Creates a normalized API error from an arbitrary error object.
 *
 * @param error The error object to normalize.
 * @param fallbackMessage The message to use if the error does not provide one.
 * @returns A normalized `ApiFailureDetails` object.
 */
export function normalizeApiError(
    error: unknown,
    fallbackMessage: string,
): ApiFailureDetails {
    if (error instanceof HttpErrorResponse) {
        const envelope = getApiErrorEnvelope(error.error);
        const code = envelope?.error.code ?? null;
        const field = envelope?.error.field ?? null;
        const message = envelope?.error.message ?? fallbackMessage;

        if (error.status === 0) {
            return {
                kind: 'network',
                status: error.status,
                code,
                field,
                message,
                userMessage: NETWORK_ERROR_MESSAGE,
            };
        }

        if (
            error.status === 401 &&
            (code === null || code === 'UNAUTHENTICATED')
        ) {
            return {
                kind: 'unauthenticated',
                status: error.status,
                code,
                field,
                message,
                userMessage: SESSION_EXPIRED_MESSAGE,
            };
        }

        if (error.status === 403 && code === 'ORIGIN_NOT_ALLOWED') {
            return {
                kind: 'server_configuration',
                status: error.status,
                code,
                field,
                message,
                userMessage: ORIGIN_NOT_ALLOWED_MESSAGE,
            };
        }

        if (error.status === 404 && code === 'SESSION_NOT_FOUND') {
            return {
                kind: 'conflict',
                status: error.status,
                code,
                field,
                message,
                userMessage: SESSION_CONFLICT_MESSAGE,
            };
        }

        return {
            kind: 'api',
            status: error.status,
            code,
            field,
            message,
            userMessage: message,
        };
    }

    if (error instanceof Error) {
        return {
            kind: 'application',
            status: null,
            code: null,
            field: null,
            message: error.message,
            userMessage: error.message,
        };
    }

    if (typeof error === 'string') {
        return {
            kind: 'application',
            status: null,
            code: null,
            field: null,
            message: error,
            userMessage: error,
        };
    }

    return {
        kind: 'application',
        status: null,
        code: null,
        field: null,
        message: fallbackMessage,
        userMessage: fallbackMessage,
    };
}

/**
 * Creates a structured log entry for an API failure.
 * @param event The name of the event that triggered the API failure.
 * @param trigger The action or context that caused the API failure.
 * @param failure The details of the API failure.
 * @returns A structured log entry for the API failure.
 */
export function createApiFailureLog(
    event: string,
    trigger: string,
    failure: ApiFailureDetails,
): ApiFailureLog {
    return {
        event,
        trigger,
        kind: failure.kind,
        status: failure.status,
        code: failure.code,
        field: failure.field,
        message: failure.message,
    };
}

/**
 * Extracts the API error envelope from a given error value if it exists and is valid.
 *
 * @param value The value to inspect for an API error envelope.
 * @returns The API error envelope if found and valid, or `null` otherwise.
 */
function getApiErrorEnvelope(value: unknown): ApiError | null {
    // if the value is not an object or does not have an 'error' property, return null
    if (typeof value !== 'object' || value === null || !('error' in value)) {
        return null;
    }

    // extract the 'error' property from the value
    const error = (value as { error?: unknown }).error;

    // if the 'error' property is not a valid API error object, return null
    if (
        typeof error !== 'object' ||
        error === null ||
        !('code' in error) ||
        !('message' in error) ||
        typeof (error as { code?: unknown }).code !== 'string' ||
        typeof (error as { message?: unknown }).message !== 'string'
    ) {
        return null;
    }

    // extract the 'field' property from the error object
    const field = (error as { field?: unknown }).field;

    // if the 'field' property exists but is not a string, return null
    if (field !== undefined && typeof field !== 'string') {
        return null;
    }

    return value as ApiError;
}
