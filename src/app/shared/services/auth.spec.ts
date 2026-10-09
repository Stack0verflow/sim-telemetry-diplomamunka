import { TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import {
    HttpTestingController,
    provideHttpClientTesting,
} from '@angular/common/http/testing';

import { User } from '../interfaces/User';
import { Auth } from './auth';
import { environment } from '../../../environments/environment';

describe('Auth', () => {
    let service: Auth;
    let httpTesting: HttpTestingController;
    let apiAuthUrl = environment.apiAuthUrl;

    beforeEach(() => {
        TestBed.configureTestingModule({
            providers: [provideHttpClient(), provideHttpClientTesting()],
        });
        service = TestBed.inject(Auth);
        httpTesting = TestBed.inject(HttpTestingController);
    });

    afterEach(() => httpTesting.verify());

    it('should be created', () => {
        expect(service).toBeTruthy();
    });

    it('clears the current authenticated user', () => {
        const user: User = {
            id: 'user-1',
            username: 'Driver',
            email: 'driver@example.com',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
        };

        service.login({ username: 'driver', password: 'password' }).subscribe();
        httpTesting.expectOne(`${apiAuthUrl}/login`).flush({ user });

        expect(service.currentUser()).toBe(user);

        service.clearCurrentUser();

        expect(service.currentUser()).toBeNull();
    });

    it('clears stale authentication when logout returns 401', () => {
        const user: User = {
            id: 'user-1',
            username: 'Driver',
            email: 'driver@example.com',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
        };

        service.login({ username: 'driver', password: 'password' }).subscribe();
        httpTesting.expectOne(`${apiAuthUrl}/login`).flush({ user });

        service.logout().subscribe({ error: () => undefined });
        httpTesting
            .expectOne(`${apiAuthUrl}/logout`)
            .flush(null, { status: 401, statusText: 'Unauthorized' });

        expect(service.currentUser()).toBeNull();
    });
});
