import { Component, OnInit } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatDialog, MatDialogModule } from '@angular/material/dialog';
import { MatIconModule } from '@angular/material/icon';
import { firstValueFrom } from 'rxjs';
import { Session } from '../../shared/interfaces/Session';
import { Game } from '../../shared/interfaces/Game';
import { Car } from '../../shared/interfaces/Car';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { Game as GameService } from '../../shared/services/game';
import { Car as CarService } from '../../shared/services/car';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { Session as SessionService } from '../../shared/services/session';
import { FilterCard } from '../../shared/elements/filter-card/filter-card';
import { ConfirmDialog } from '../../shared/elements/confirm-dialog/confirm-dialog';
import {
    SessionCard,
    SessionVisibilityChange,
} from '../../shared/elements/session-card/session-card';
import { Common } from '../../shared/services/common';
import { SessionSynchronization } from '../../shared/services/session-synchronization';
import { User as UserService } from '../../shared/services/user';
import {
    createApiFailureLog,
    normalizeApiError,
} from '../../shared/utilities/api-error';

@Component({
    selector: 'app-sessions',
    imports: [
        MatIconModule,
        MatButtonModule,
        MatDialogModule,
        FilterCard,
        SessionCard,
    ],
    templateUrl: './sessions.html',
    styleUrl: './sessions.scss',
})
export class Sessions implements OnInit {
    games: Game[] = [];
    cars: Car[] = [];
    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];
    sessions: Session[] = [];

    selectedGame: string = '';
    selectedCar: string = '';
    selectedTrack: string = '';
    selectedConditions: string = '';

    bulkSynchronizationPending: boolean = false;
    private readonly pendingCloudActionSessionIds = new Set<string>();

    constructor(
        private gameService: GameService,
        private carService: CarService,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private sessionService: SessionService,
        private sessionSyncService: SessionSynchronization,
        private userService: UserService,
        private commonService: Common,
        private dialog: MatDialog,
    ) {}

    ngOnInit(): void {
        this.loadInitialData();
    }

    async loadInitialData(): Promise<void> {
        [this.games, this.cars, this.tracks, this.trackLayouts, this.sessions] =
            await Promise.all([
                this.gameService.getAllGames(),
                this.carService.getAllCars(),
                this.trackService.getAllTracks(),
                this.trackLayoutService.getAllTrackLayouts(),
                this.sessionService.getAllSessions(),
            ]);

        this.sortSessions();
    }

    /**
     * Synchronizes every eligible local session regardless of the automatic
     * synchronization settings or active filters.
     */
    async synchronizeAllSessions(): Promise<void> {
        if (this.bulkSynchronizationPending || this.hasPendingCloudActions()) {
            return;
        }

        this.bulkSynchronizationPending = true;

        try {
            try {
                const settings = this.userService.getSettings();
                await this.sessionSyncService.synchronizeAll(
                    settings.synced_session_visibility,
                );
            } catch (error) {
                this.reportCloudActionFailure(
                    error,
                    'Session synchronization failed',
                    'session-history-sync-all',
                );
                return;
            }

            try {
                this.sessions = await this.sessionService.getAllSessions();
                this.sortSessions();
                this.commonService.openSnackBar(
                    'Sessions synchronized',
                    'success',
                );
            } catch (error) {
                this.reportRefreshFailure(error, 'session-history-sync-all');
            }
        } finally {
            this.bulkSynchronizationPending = false;
        }
    }

    /**
     * Explicitly synchronizes a single session. This uses the manual
     * single-session path, which can restore a previously excluded session.
     *
     * @param session The session to synchronize.
     */
    async synchronizeSession(session: Session): Promise<void> {
        await this.runCardCloudAction(
            session,
            'session-card-upload',
            'Session synchronization failed',
            'Session synchronized',
            async () => {
                const settings = this.userService.getSettings();
                await this.sessionSyncService.synchronizeOne(
                    session.id,
                    settings.synced_session_visibility,
                );
            },
        );
    }

    /**
     * Changes a synchronized session's remote visibility.
     *
     * @param change Whether the session should be public or not.
     */
    async updateSessionVisibility(
        change: SessionVisibilityChange,
    ): Promise<void> {
        await this.runCardCloudAction(
            change.session,
            'session-card-visibility',
            'Session visibility update failed',
            change.isPublic
                ? 'Session is now public'
                : 'Session is now private',
            () =>
                this.sessionSyncService.updateVisibility(
                    change.session.id,
                    change.isPublic,
                ),
        );
    }

    /**
     * Opens a confirmation dialog and removes the session only after
     * the user confirms the removal.
     *
     * @param session The session to remove from the server.
     */
    async confirmRemoteRemoval(session: Session): Promise<void> {
        if (this.isCloudActionPending(session.id)) {
            return;
        }

        const dialogRef = this.dialog.open(ConfirmDialog, {
            panelClass: 'confirm-dialog-panel',
        });
        dialogRef.componentRef?.setInput('title', 'Remove session from server');
        dialogRef.componentRef?.setInput(
            'description',
            'The session will remain available locally and will be excluded from automatic and mass synchronization. You can manually upload it again later.',
        );
        dialogRef.componentRef?.setInput('cancelButtonTitle', 'Cancel');
        dialogRef.componentRef?.setInput('confirmButtonTitle', 'Remove');

        const confirmed = await firstValueFrom(dialogRef.afterClosed());
        if (!confirmed) {
            return;
        }

        await this.runCardCloudAction(
            session,
            'session-card-delete',
            'Session removal failed',
            'Session removed from server',
            () => this.sessionSyncService.removeRemote(session.id),
        );
    }

    /**
     * Reports whether a cloud operation is currently in progress.
     */
    isCloudActionPending(sessionId: string): boolean {
        return (
            this.bulkSynchronizationPending ||
            this.pendingCloudActionSessionIds.has(sessionId)
        );
    }

    /**
     * Reports whether any cloud operation is pending.
     */
    hasPendingCloudActions(): boolean {
        return this.pendingCloudActionSessionIds.size > 0;
    }

    getGameNames(): string[] {
        const gamesIds: string[] = this.sessions.flatMap((s) => s.game_id);
        return Array.from(
            new Set(
                this.games
                    .filter((g) => gamesIds.includes(g.id))
                    .flatMap((g) => g.name),
            ),
        );
    }

    getTrackNames(): string[] {
        const layoutIds: string[] = this.sessions.flatMap((s) => s.layout_id);
        const trackIds: string[] = this.trackLayouts
            .filter((l) => layoutIds.includes(l.id))
            .flatMap((l) => l.track_id);
        return Array.from(
            new Set(
                this.tracks
                    .filter((t) => trackIds.includes(t.id))
                    .flatMap((t) => t.name),
            ),
        );
    }

    getCarNames(): string[] {
        const carIds: string[] = this.sessions.flatMap((s) => s.car_id);
        return Array.from(
            new Set(
                this.cars
                    .filter((c) => carIds.includes(c.id))
                    .flatMap((c) => c.name),
            ),
        );
    }

    getConditionNames(): string[] {
        return Array.from(new Set(this.sessions.flatMap((s) => s.conditions)));
    }

    updateSelectedGame(selectedGame: string): void {
        this.selectedGame = selectedGame;
    }

    updateSelectedTrack(selectedTrack: string): void {
        this.selectedTrack = selectedTrack;
    }

    updateSelectedCar(selectedCar: string): void {
        this.selectedCar = selectedCar;
    }

    updateSelectedConditions(selectedConditions: string): void {
        this.selectedConditions = selectedConditions;
    }

    getSessions(): Session[] {
        const selectedGameId: string =
            this.games.find((g) => g.name === this.selectedGame)?.id || '';
        const selectedTrackId: string =
            this.tracks.find((t) => t.name === this.selectedTrack)?.id || '';
        const selectedLayoutId: string =
            this.trackLayouts.find((l) => l.track_id === selectedTrackId)?.id ||
            '';
        const selectedCarId: string =
            this.cars.find((c) => c.name === this.selectedCar)?.id || '';
        return this.sessions.filter(
            (s) =>
                (!this.selectedGame ||
                    this.selectedGame === 'All' ||
                    s.game_id === selectedGameId) &&
                (!this.selectedTrack ||
                    this.selectedTrack === 'All' ||
                    s.layout_id === selectedLayoutId) &&
                (!this.selectedCar ||
                    this.selectedCar === 'All' ||
                    s.car_id === selectedCarId) &&
                (!this.selectedConditions ||
                    this.selectedConditions === 'All' ||
                    s.conditions === this.selectedConditions),
        );
    }

    getGameAbbreviationById(gameId: string): string {
        return this.games.find((g) => g.id === gameId)?.abbreviation || '';
    }

    getTrackAbbreviationByLayoutId(layoutId: string): string {
        const layout = this.trackLayouts.find((l) => l.id === layoutId);
        return (
            this.tracks.find((t) => t.id === layout?.track_id)?.abbreviation ||
            ''
        );
    }

    getCarName(carName: string): string {
        return this.cars.find((c) => c.id === carName)?.name || '';
    }

    /**
     * Runs one card action, refreshes that card after success and maintains its
     * pending state for the complete operation.
     *
     * @param session The session affected by the cloud action.
     * @param trigger The action that triggered the cloud operation.
     * @param fallbackMessage The message to display if the operation fails.
     * @param successMessage The message to display if the operation succeeds.
     * @param operation The asynchronous operation to execute for the cloud action.
     */
    private async runCardCloudAction(
        session: Session,
        trigger: string,
        fallbackMessage: string,
        successMessage: string,
        operation: () => Promise<void>,
    ): Promise<void> {
        if (this.isCloudActionPending(session.id)) {
            return;
        }

        this.pendingCloudActionSessionIds.add(session.id);

        try {
            try {
                await operation();
            } catch (error) {
                this.reportCloudActionFailure(error, fallbackMessage, trigger);
                return;
            }

            try {
                await this.refreshSession(session.id);
                this.commonService.openSnackBar(successMessage, 'success');
            } catch (error) {
                this.reportRefreshFailure(error, trigger);
            }
        } finally {
            this.pendingCloudActionSessionIds.delete(session.id);
        }
    }

    /**
     * Reloads and replaces a local session without changing the active
     * filters or unrelated cards.
     *
     * @param sessionId The ID of the session to refresh.
     */
    private async refreshSession(sessionId: string): Promise<void> {
        const refreshedSession =
            await this.sessionService.getSessionById(sessionId);
        const sessionIndex = this.sessions.findIndex(
            (session) => session.id === sessionId,
        );

        if (sessionIndex === -1) {
            this.sessions.push(refreshedSession);
        } else {
            this.sessions[sessionIndex] = refreshedSession;
        }

        this.sortSessions();
    }

    /**
     * Sorts the sessions in descending order based on their end time.
     */
    private sortSessions(): void {
        this.sessions.sort((a, b) =>
            a.ended_at < b.ended_at ? 1 : a.ended_at > b.ended_at ? -1 : 0,
        );
    }

    /**
     * Reports a failure that occurred during a cloud action.
     *
     * @param error The error object thrown by the failed operation.
     * @param fallbackMessage The message to display if the operation fails.
     * @param trigger The action that triggered the cloud operation.
     */
    private reportCloudActionFailure(
        error: unknown,
        fallbackMessage: string,
        trigger: string,
    ): void {
        const failure = normalizeApiError(error, fallbackMessage);
        console.error(
            'Failed to update session cloud status:',
            createApiFailureLog(
                'session_synchronization_failed',
                trigger,
                failure,
            ),
        );
        this.commonService.openSnackBar(failure.userMessage, 'error');
    }

    /**
     * Reports a failure that occurred while refreshing a local session.
     *
     * @param error The error object thrown by the failed refresh operation.
     * @param trigger The action that triggered the refresh.
     */
    private reportRefreshFailure(error: unknown, trigger: string): void {
        const failure = normalizeApiError(
            error,
            'Failed to refresh local session data',
        );
        console.error(
            'Session cloud action succeeded, but the local session refresh failed:',
            createApiFailureLog('session_refresh_failed', trigger, failure),
        );
        this.commonService.openSnackBar(
            `Cloud action succeeded, but the session view could not be refreshed: ${failure.userMessage}`,
            'error',
        );
    }
}
