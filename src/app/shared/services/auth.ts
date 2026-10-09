import { Injectable, signal, computed } from '@angular/core';
import { environment } from '../../../environments/environment';
import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { inject } from '@angular/core';
import { Observable, of, throwError } from 'rxjs';
import { catchError, map, tap } from 'rxjs/operators';
import { User as UserModel } from '../interfaces/User';
import type { LoginRequest, AuthResponse } from '../interfaces/Api';

@Injectable({
    providedIn: 'root',
})
export class Auth {
    private readonly http = inject(HttpClient);
    private readonly authUrl = environment.apiAuthUrl;

    private readonly currentUserState = signal<UserModel | null>(null);
    readonly currentUser = this.currentUserState.asReadonly();
    readonly isAuthenticated = computed(() => this.currentUser() !== null);

    login(request: LoginRequest): Observable<UserModel> {
        return this.http
            .post<AuthResponse>(`${this.authUrl}/login`, request, {
                withCredentials: true,
            })
            .pipe(
                map((response) => response.user),
                tap((user) => this.currentUserState.set(user)),
            );
    }

    me(): Observable<UserModel | null> {
        return this.http
            .get<AuthResponse>(`${this.authUrl}/me`, {
                withCredentials: true,
            })
            .pipe(
                map((response) => response.user),
                tap((user) => this.currentUserState.set(user)),
                catchError((error: HttpErrorResponse) => {
                    if (error.status === 401) {
                        this.clearCurrentUser();
                        return of(null);
                    }

                    return throwError(() => error);
                }),
            );
    }

    logout(): Observable<void> {
        return this.http
            .post<void>(`${this.authUrl}/logout`, null, {
                withCredentials: true,
            })
            .pipe(
                tap(() => this.clearCurrentUser()),
                catchError((error: HttpErrorResponse) => {
                    if (error.status === 401) {
                        this.clearCurrentUser();
                    }

                    return throwError(() => error);
                }),
            );
    }

    /**
     * Clears the current authenticated user from the state.
     * This will also update the `isAuthenticated` computed signal accordingly.
     */
    clearCurrentUser(): void {
        this.currentUserState.set(null);
    }
}
