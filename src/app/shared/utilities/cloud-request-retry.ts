import { HttpErrorResponse } from '@angular/common/http';
import { MonoTypeOperatorFunction, retry, throwError, timer } from 'rxjs';

/**
 * The delays between retry attempts, in milliseconds.
 */
const RETRY_DELAYS_MS = [1000, 2000] as const;

/**
 * Retries a cloud request upon transient failures, like network errors or
 * server-side issues.
 *
 * The operator resubscribes to the original observable, so callers can build
 * an immutable request once and reuse it for every attempt.
 */
export function retryCloudRequest<T>(): MonoTypeOperatorFunction<T> {
    return retry({
        count: RETRY_DELAYS_MS.length,
        delay: (error: unknown, retryCount: number) => {
            if (!isRetryableCloudRequestError(error)) {
                return throwError(() => error);
            }

            return timer(RETRY_DELAYS_MS[retryCount - 1]);
        },
    });
}

/**
 * Returns whether an HTTP failure is transient and safe to retry.
 * Transient failures include network errors (status 0) and
 * server-side errors (status 5xx).
 */
function isRetryableCloudRequestError(error: unknown): boolean {
    return (
        error instanceof HttpErrorResponse &&
        (error.status === 0 || (error.status >= 500 && error.status < 600))
    );
}
