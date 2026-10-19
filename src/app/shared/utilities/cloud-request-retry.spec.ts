import { HttpErrorResponse } from '@angular/common/http';
import { fakeAsync, tick } from '@angular/core/testing';
import { defer, of, throwError } from 'rxjs';
import { retryCloudRequest } from './cloud-request-retry';

describe('retryCloudRequest', () => {
    it('retries network failures after one second', fakeAsync(() => {
        const networkError = new HttpErrorResponse({ status: 0 });
        let attempts = 0;
        let result: string | undefined;

        defer(() => {
            attempts++;
            return attempts === 1
                ? throwError(() => networkError)
                : of('synchronized');
        })
            .pipe(retryCloudRequest())
            .subscribe((value) => (result = value));

        expect(attempts).toBe(1);

        tick(999);
        expect(attempts).toBe(1);

        tick(1);
        expect(attempts).toBe(2);
        expect(result).toBe('synchronized');
    }));

    it('uses one-second and two-second delays for three total attempts', fakeAsync(() => {
        const serverError = new HttpErrorResponse({ status: 503 });
        let attempts = 0;
        let result: string | undefined;

        defer(() => {
            attempts++;
            return attempts < 3
                ? throwError(() => serverError)
                : of('synchronized');
        })
            .pipe(retryCloudRequest())
            .subscribe((value) => (result = value));

        expect(attempts).toBe(1);

        tick(1000);
        expect(attempts).toBe(2);

        tick(1999);
        expect(attempts).toBe(2);

        tick(1);
        expect(attempts).toBe(3);
        expect(result).toBe('synchronized');
    }));

    it('rethrows the final transient failure after the third attempt', fakeAsync(() => {
        const serverError = new HttpErrorResponse({ status: 599 });
        let attempts = 0;
        let receivedError: unknown;

        defer(() => {
            attempts++;
            return throwError(() => serverError);
        })
            .pipe(retryCloudRequest())
            .subscribe({ error: (error) => (receivedError = error) });

        tick(3000);

        expect(attempts).toBe(3);
        expect(receivedError).toBe(serverError);
    }));

    it('does not retry non-transient or non-HTTP failures', () => {
        const errors: unknown[] = [
            new HttpErrorResponse({ status: 400 }),
            new HttpErrorResponse({ status: 401 }),
            new HttpErrorResponse({ status: 403 }),
            new HttpErrorResponse({ status: 404 }),
            new Error('Invalid response'),
        ];

        for (const expectedError of errors) {
            let attempts = 0;
            let receivedError: unknown;

            defer(() => {
                attempts++;
                return throwError(() => expectedError);
            })
                .pipe(retryCloudRequest())
                .subscribe({ error: (error) => (receivedError = error) });

            expect(attempts).toBe(1);
            expect(receivedError).toBe(expectedError);
        }
    });
});
