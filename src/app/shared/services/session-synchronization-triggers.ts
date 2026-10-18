import { inject, Injectable } from '@angular/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import {
    AnalysisStatusChangedEvent,
    SessionFinalizedEvent,
} from '../interfaces/Session';
import { UserSettings } from '../interfaces/User';
import { createApiFailureLog, normalizeApiError } from '../utilities/api-error';
import { Auth } from './auth';
import { SessionSynchronization } from './session-synchronization';
import { User } from './user';

@Injectable({
    providedIn: 'root',
})
export class SessionSynchronizationTriggers {
    private readonly authService = inject(Auth);
    private readonly sessionSynchronizationService = inject(
        SessionSynchronization,
    );
    private readonly userService = inject(User);

    private initializationPromise: Promise<void> | null = null;
    private sessionFinalizedUnlisten: UnlistenFn | null = null;
    private analysisStatusUnlisten: UnlistenFn | null = null;

    /**
     * Registers the application-lifetime session synchronization listeners.
     * Repeated calls share the same initialization attempt.
     */
    initialize(): Promise<void> {
        if (this.initializationPromise) {
            return this.initializationPromise;
        }

        this.initializationPromise = this.registerListeners().catch((error) => {
            this.initializationPromise = null;
            throw error;
        });

        return this.initializationPromise;
    }

    /**
     * Registers both listeners atomically. If the second registration fails,
     * the first listener is removed so a later initialization can safely retry.
     */
    private async registerListeners(): Promise<void> {
        const sessionFinalizedUnlisten = await listen<SessionFinalizedEvent>(
            'session_finalized',
            (event) => this.handleSessionFinalized(event.payload),
        );

        try {
            const analysisStatusUnlisten =
                await listen<AnalysisStatusChangedEvent>(
                    'analysis_status_changed',
                    (event) => this.handleAnalysisStatusChanged(event.payload),
                );

            this.sessionFinalizedUnlisten = sessionFinalizedUnlisten;
            this.analysisStatusUnlisten = analysisStatusUnlisten;
        } catch (error) {
            sessionFinalizedUnlisten();
            this.sessionFinalizedUnlisten = null;
            this.analysisStatusUnlisten = null;
            throw error;
        }
    }

    /**
     * Handles a committed session event using the settings saved at event time.
     */
    private handleSessionFinalized(event: SessionFinalizedEvent): void {
        try {
            const settings = this.getEligibleSettings();
            if (!settings) {
                return;
            }

            this.synchronizeSession(
                event.session_id,
                settings,
                'session-finalized',
            );
        } catch (error) {
            this.logSynchronizationFailure(error, 'session-finalized');
        }
    }

    /**
     * Handles only terminal analysis updates using the settings saved at event time.
     *
     * @param event The `AnalysisStatusChangedEvent` containing the session ID and new status.
     */
    private handleAnalysisStatusChanged(
        event: AnalysisStatusChangedEvent,
    ): void {
        try {
            const settings = this.getEligibleSettings();
            if (!settings) {
                return;
            }

            // only handle completed and failed analysis updates
            if (event.status !== 'completed' && event.status !== 'failed') {
                return;
            }

            this.synchronizeSession(
                event.session_id,
                settings,
                'analysis-status-changed',
            );
        } catch (error) {
            this.logSynchronizationFailure(error, 'analysis-status-changed');
        }
    }

    /**
     * Reads the latest saved user settings and applies the background-sync guards.
     *
     * @returns The user settings if the automatic session synchronization is enabled,
     * the session synchronization mode is set to 'after_session', and the user is
     * authenticated, otherwise returns null.
     */
    private getEligibleSettings(): UserSettings | null {
        const settings = this.userService.getSettings();

        if (
            !settings.auto_sync_sessions ||
            settings.session_sync_mode !== 'after_session' ||
            !this.authService.currentUser()
        ) {
            return null;
        }

        return settings;
    }

    /**
     * Enqueues background synchronization and contains failures locally so an
     * event callback can never produce an unhandled promise rejection.
     *
     * @param sessionId The ID of the session to synchronize.
     * @param settings The user settings to use for synchronization.
     * @param trigger The event trigger that caused the synchronization attempt.
     */
    private synchronizeSession(
        sessionId: string,
        settings: UserSettings,
        trigger: string,
    ): void {
        void this.sessionSynchronizationService
            .synchronizeOneAutomatically(
                sessionId,
                settings.synced_session_visibility,
            )
            .catch((error) => this.logSynchronizationFailure(error, trigger));
    }

    /**
     * Logs a structured background failure without showing user-facing UI.
     *
     * @param error The error that occurred during synchronization.
     * @param trigger The event trigger that caused the synchronization attempt.
     */
    private logSynchronizationFailure(error: unknown, trigger: string): void {
        console.error(
            'Failed to synchronize a session automatically:',
            createApiFailureLog(
                'session_synchronization_failed',
                trigger,
                normalizeApiError(
                    error,
                    'Automatic session synchronization failed',
                ),
            ),
        );
    }
}
