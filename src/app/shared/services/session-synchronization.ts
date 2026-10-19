import { HttpErrorResponse } from '@angular/common/http';
import { inject, Injectable } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { ApiError } from '../interfaces/Api';
import {
    Session as SessionModel,
    SessionSyncMetadataUpdate,
} from '../interfaces/Session';
import {
    SessionDeleteResponse,
    SessionManifest,
    SessionSyncResponse,
    SessionUpsertRequest,
    SessionVisibilityResponse,
} from '../interfaces/SessionApi';
import { SessionVisibility, User } from '../interfaces/User';
import { Auth } from './auth';
import { Session as SessionService } from './session';
import { normalizeSessionId } from '../utilities/session-canonicalization';

/**
 * Maximum number of sessions to synchronize in a single batch.
 */
const MAX_SYNC_BATCH_SIZE = 50;
const SUCCESSFUL_SYNC_STATUSES = ['created', 'updated', 'unchanged'] as const;

/**
 * Represents a session that has been prepared for synchronization, including its
 * local session object, the remote manifest (if any) and the upsert request to be sent.
 */
interface PreparedSession {
    localSession: SessionModel;
    manifest: SessionManifest | undefined;
    request: SessionUpsertRequest;
}

@Injectable({
    providedIn: 'root',
})
export class SessionSynchronization {
    private readonly authService = inject(Auth);
    private readonly sessionService = inject(SessionService);
    private operationQueue: Promise<void> = Promise.resolve();

    /**
     * Synchronizes all sessions for the authenticated user with the remote API.
     *
     * @param defaultVisibility The default visibility to apply to sessions
     * during synchronization.
     */
    synchronizeAll(defaultVisibility: SessionVisibility): Promise<void> {
        return this.enqueue(() =>
            this.runWithAuthenticationHandling(() =>
                this.synchronizeAllInternal(defaultVisibility),
            ),
        );
    }

    /**
     * Synchronizes a single session of the authenticated user with the remote API.
     *
     * @param sessionId The session ID to synchronize.
     * @param defaultVisibility The default visibility to apply to the session
     * during synchronization.
     */
    synchronizeOne(
        sessionId: string,
        defaultVisibility: SessionVisibility,
    ): Promise<void> {
        return this.enqueue(() =>
            this.runWithAuthenticationHandling(() =>
                this.synchronizeOneInternal(sessionId, defaultVisibility),
            ),
        );
    }

    /**
     * Synchronizes a single session in response to a background application event.
     * Unlike explicit single-session synchronization, this preserves local
     * exclusions and ownership boundaries.
     *
     * @param sessionId The session ID to synchronize.
     * @param defaultVisibility The default visibility to apply to the session
     * during synchronization.
     */
    synchronizeOneAutomatically(
        sessionId: string,
        defaultVisibility: SessionVisibility,
    ): Promise<void> {
        return this.enqueue(async () => {
            // authentication may have disappeared while this operation waited
            // behind another synchronization operation
            if (!this.authService.currentUser()) {
                return;
            }

            await this.runWithAuthenticationHandling(() =>
                this.synchronizeOneInternal(sessionId, defaultVisibility, true),
            );
        });
    }

    /**
     * Synchronizes only the supplied sessions after their setup links were marked
     * for repair. Unlike explicit single-session synchronization, this preserves
     * the bulk filtering rules for excluded and foreign-owned sessions.
     *
     * @param sessionIds The local session IDs selected for setup-link repair.
     * @param defaultVisibility The default visibility to apply to the sessions.
     */
    synchronizeSetupLinks(
        sessionIds: readonly string[],
        defaultVisibility: SessionVisibility,
    ): Promise<void> {
        const selectedSessionIds = new Set(sessionIds);

        return this.enqueue(() =>
            this.runWithAuthenticationHandling(() =>
                this.synchronizeAllInternal(
                    defaultVisibility,
                    selectedSessionIds,
                ),
            ),
        );
    }

    /**
     * Removes a synchronized session from the remote server while keeping the
     * local session excluded from future automatic and bulk synchronization.
     *
     * @param sessionId The local session ID to remove remotely.
     */
    removeRemote(sessionId: string): Promise<void> {
        return this.enqueue(() =>
            this.runWithAuthenticationHandling(() =>
                this.removeRemoteInternal(sessionId),
            ),
        );
    }

    /**
     * Changes the visibility of a synchronized remote session without changing
     * its canonical metadata hash.
     *
     * @param sessionId The local session ID whose visibility should be changed.
     * @param isPublic Whether the remote session should be public or not.
     */
    updateVisibility(sessionId: string, isPublic: boolean): Promise<void> {
        return this.enqueue(() =>
            this.runWithAuthenticationHandling(() =>
                this.updateVisibilityInternal(sessionId, isPublic),
            ),
        );
    }

    /**
     * Adds an operation to the synchronization queue. This builds a promise chain
     * that executes synchronization operations sequentially. The internal queue tail
     * always recovers, so one failure does not prevent later operations.
     */
    private enqueue(operation: () => Promise<void>): Promise<void> {
        const result = this.operationQueue.then(operation);
        this.operationQueue = result.catch(() => undefined);

        return result;
    }

    /**
     * Performs a single remote deletion and persists the resulting local state.
     *
     * @param sessionId The local session ID to remove remotely.
     */
    private async removeRemoteInternal(sessionId: string): Promise<void> {
        const user = this.requireAuthenticatedUser();
        const session = await this.sessionService.getSessionById(sessionId);
        this.requireCompatibleOwner(session, user);
        this.requireSynchronizedSession(session);

        const canonicalId = normalizeSessionId(session.id);

        try {
            const response = await firstValueFrom(
                this.sessionService.deleteRemoteSession(canonicalId),
            );
            this.validateDeleteResponse(canonicalId, response);
        } catch (error) {
            if (!this.isOwnedSessionNotFound(error, session, user)) {
                throw error;
            }
        }

        // if the deletion was successful or the session was not found remotely,
        // update the local sync metadata
        await this.sessionService.updateSyncMetadata([
            {
                id: session.id,
                is_synced: false,
                sync_excluded: true,
                sync_owner_id: session.sync_owner_id ?? user.id,
                server_is_public: null,
                last_synced_metadata_hash: null,
                needs_setup_link_refresh: session.needs_setup_link_refresh,
            },
        ]);
    }

    /**
     * Performs a visibility update and persists only the changed remote
     * visibility alongside the session's existing synchronization metadata.
     *
     * @param sessionId The local session ID whose visibility should be changed.
     * @param isPublic Whether the remote session should be public or not.
     */
    private async updateVisibilityInternal(
        sessionId: string,
        isPublic: boolean,
    ): Promise<void> {
        const user = this.requireAuthenticatedUser();
        const session = await this.sessionService.getSessionById(sessionId);
        this.requireCompatibleOwner(session, user);
        this.requireSynchronizedSession(session);

        const canonicalId = normalizeSessionId(session.id);

        const response = await firstValueFrom(
            this.sessionService.updateRemoteVisibility(canonicalId, isPublic),
        );
        this.validateVisibilityResponse(canonicalId, isPublic, response);

        // update the local sync metadata with the new visibility
        await this.sessionService.updateSyncMetadata([
            {
                id: session.id,
                is_synced: session.is_synced,
                sync_excluded: session.sync_excluded,
                sync_owner_id: session.sync_owner_id ?? user.id,
                server_is_public: isPublic,
                last_synced_metadata_hash: session.last_synced_metadata_hash,
                needs_setup_link_refresh: session.needs_setup_link_refresh,
            },
        ]);
    }

    /**
     * Synchronizes all sessions for the authenticated user with the remote API.
     * This method performs the actual synchronization logic for all sessions.
     *
     * @param defaultVisibility The default visibility to apply to sessions
     * during synchronization.
     */
    private async synchronizeAllInternal(
        defaultVisibility: SessionVisibility,
        selectedSessionIds?: ReadonlySet<string>,
    ): Promise<void> {
        const user = this.requireAuthenticatedUser();
        const sessions = await this.sessionService.getAllSessions();
        const manifests = await firstValueFrom(
            this.sessionService.getManifests(),
        );
        const manifestsById = new Map(
            manifests.map((manifest) => [manifest.id, manifest]),
        );

        const preparedSessions: PreparedSession[] = [];
        const canonicalIds = new Set<string>();
        for (const session of sessions) {
            // subset synchronization only processes explicitly selected local IDs
            if (selectedSessionIds && !selectedSessionIds.has(session.id)) {
                continue;
            }

            // skip sessions that are excluded from synchronization or owned by another user
            if (
                session.sync_excluded ||
                this.isOwnedByAnotherUser(session, user)
            ) {
                continue;
            }

            const preparedSession = await this.prepareSession(
                session,
                manifestsById,
                defaultVisibility,
            );

            if (canonicalIds.has(preparedSession.request.id)) {
                throw new Error(
                    `Session synchronization contains duplicate canonical ID ${preparedSession.request.id}`,
                );
            }

            canonicalIds.add(preparedSession.request.id);
            preparedSessions.push(preparedSession);
        }

        preparedSessions.sort((left, right) =>
            this.compareStrings(left.request.id, right.request.id),
        );

        const metadataRepairs: SessionSyncMetadataUpdate[] = [];
        const uploads: PreparedSession[] = [];
        for (const prepared of preparedSessions) {
            // if the session does not need setup link refresh and matches the manifest,
            // it only requires metadata repair and does not need to be uploaded
            if (
                prepared.manifest &&
                !prepared.localSession.needs_setup_link_refresh &&
                this.matchesManifest(prepared.request, prepared.manifest)
            ) {
                metadataRepairs.push(
                    this.synchronizedMetadata(prepared, user.id),
                );
            } else {
                uploads.push(prepared);
            }
        }

        // update local metadata if needed
        if (metadataRepairs.length > 0) {
            await this.sessionService.updateSyncMetadata(metadataRepairs);
        }

        // upload the prepared sessions in batches
        for (
            let batchStart = 0;
            batchStart < uploads.length;
            batchStart += MAX_SYNC_BATCH_SIZE
        ) {
            const batch = uploads.slice(
                batchStart,
                batchStart + MAX_SYNC_BATCH_SIZE,
            );
            const requests = batch.map((prepared) => prepared.request);
            const response = await firstValueFrom(
                this.sessionService.syncSessions(requests),
            );

            this.validateSyncResponse(requests, response);
            await this.sessionService.updateSyncMetadata(
                batch.map((prepared) =>
                    this.synchronizedMetadata(prepared, user.id),
                ),
            );
        }
    }

    /**
     * Synchronizes a single session of the authenticated user with the remote API.
     * This method performs the actual synchronization logic for a single session.
     *
     * @param sessionId The session ID to synchronize.
     * @param defaultVisibility The default visibility to apply to the session
     * during synchronization.
     * @param respectBulkEligibility Whether to respect bulk eligibility rules
     * during synchronization or not.
     */
    private async synchronizeOneInternal(
        sessionId: string,
        defaultVisibility: SessionVisibility,
        respectBulkEligibility = false,
    ): Promise<void> {
        const user = this.requireAuthenticatedUser();
        const session = await this.sessionService.getSessionById(sessionId);

        if (
            respectBulkEligibility &&
            (session.sync_excluded || this.isOwnedByAnotherUser(session, user))
        ) {
            return;
        }

        if (!respectBulkEligibility) {
            this.requireCompatibleOwner(session, user);
        }

        const manifests = await firstValueFrom(
            this.sessionService.getManifests(),
        );
        const manifestsById = new Map(
            manifests.map((manifest) => [manifest.id, manifest]),
        );
        const preparedSession = await this.prepareSession(
            session,
            manifestsById,
            defaultVisibility,
        );

        // if the session does not need setup link refresh and matches the manifest,
        // it only requires metadata repair and does not need to be uploaded
        if (
            preparedSession.manifest &&
            !session.needs_setup_link_refresh &&
            this.matchesManifest(
                preparedSession.request,
                preparedSession.manifest,
            )
        ) {
            await this.sessionService.updateSyncMetadata([
                this.synchronizedMetadata(preparedSession, user.id),
            ]);
            return;
        }

        // upsert the session to the server
        const response = await firstValueFrom(
            this.sessionService.upsertSession(preparedSession.request),
        );

        this.validateSyncResponse([preparedSession.request], response);
        await this.sessionService.updateSyncMetadata([
            this.synchronizedMetadata(preparedSession, user.id),
        ]);
    }

    /**
     * Canonicalizes a session, locates its manifest by canonical ID and applies
     * the visibility without changing the metadata hash.
     *
     * @param session The local session to prepare.
     * @param manifestsById A map of session manifests keyed by their canonical IDs.
     * @param defaultVisibility The visibility to apply if the session does not have one.
     * @returns A `PreparedSession` object containing the local session, its manifest and
     * the upsert request itself.
     */
    private async prepareSession(
        session: SessionModel,
        manifestsById: ReadonlyMap<string, SessionManifest>,
        defaultVisibility: SessionVisibility,
    ): Promise<PreparedSession> {
        const fallbackVisibility =
            session.server_is_public ?? defaultVisibility === 'public';
        const canonicalRequest =
            await this.sessionService.sessionToUpsertRequest(
                session,
                fallbackVisibility,
            );
        const manifest = manifestsById.get(canonicalRequest.id);
        const isPublic = manifest?.isPublic ?? fallbackVisibility;
        const request =
            canonicalRequest.isPublic === isPublic
                ? canonicalRequest
                : { ...canonicalRequest, isPublic };

        return { localSession: session, manifest, request };
    }

    /**
     * Creates a synchronization metadata for a prepared session and user,
     * which needs to be updated after a successful synchronization.
     */
    private synchronizedMetadata(
        session: PreparedSession,
        userId: string,
    ): SessionSyncMetadataUpdate {
        return {
            id: session.localSession.id,
            is_synced: true,
            sync_excluded: false,
            sync_owner_id: userId,
            server_is_public: session.request.isPublic,
            last_synced_metadata_hash: session.request.metadataHash,
            needs_setup_link_refresh: false,
        };
    }

    /**
     * Checks if a session upsert request matches its corresponding manifest.
     */
    private matchesManifest(
        request: SessionUpsertRequest,
        manifest: SessionManifest,
    ): boolean {
        return (
            manifest.id === request.id &&
            manifest.metadataHash === request.metadataHash &&
            manifest.isPublic === request.isPublic
        );
    }

    /**
     * Validates the synchronization response from the API against the original requests.
     *
     * @param requests The list of session upsert requests that were sent.
     * @param response The response received from the API.
     * @throws An error if the response is invalid or does not match the requests.
     */
    private validateSyncResponse(
        requests: SessionUpsertRequest[],
        response: SessionSyncResponse | null | undefined,
    ): void {
        // validate that the response contains the expected number of results
        if (
            !response ||
            !Array.isArray(response.results) ||
            response.results.length !== requests.length
        ) {
            throw new Error(
                'Session synchronization returned an invalid result count',
            );
        }

        // validate that each result corresponds to the expected request and has a valid status
        response.results.forEach((result, index) => {
            const request = requests[index];

            if (
                !result ||
                result.id !== request.id ||
                !SUCCESSFUL_SYNC_STATUSES.includes(result.status) ||
                result.metadataHash !== request.metadataHash ||
                result.isPublic !== request.isPublic
            ) {
                throw new Error(
                    `Session synchronization returned an invalid result for ${request.id}`,
                );
            }
        });
    }

    /**
     * Validates the deletion response from the API after deleting one remote session.
     *
     * @param sessionId The local session ID that was requested to be deleted.
     * @param response The response received from the API.
     */
    private validateDeleteResponse(
        sessionId: string,
        response: SessionDeleteResponse | null | undefined,
    ): void {
        if (
            !response ||
            !Array.isArray(response.results) ||
            response.results.length !== 1 ||
            response.results[0]?.id !== sessionId ||
            response.results[0].status !== 'deleted'
        ) {
            throw new Error(
                `Session deletion returned an invalid result for ${sessionId}`,
            );
        }
    }

    /**
     * Validates the visibility response from the API after changing one session's visibility.
     *
     * @param sessionId The local session ID whose visibility was changed.
     * @param isPublic The expected visibility status of the remote session.
     * @param response The response received from the API.
     */
    private validateVisibilityResponse(
        sessionId: string,
        isPublic: boolean,
        response: SessionVisibilityResponse | null | undefined,
    ): void {
        if (
            !response ||
            response.id !== sessionId ||
            response.isPublic !== isPublic
        ) {
            throw new Error(
                `Session visibility update returned an invalid result for ${sessionId}`,
            );
        }
    }

    /**
     * Runs the given operation and handles authentication errors.
     * Clears the current authenticated user if an authentication error occurs.
     *
     * @param operation The operation to run with authentication handling.
     * @returns A promise that resolves when the operation completes.
     * @throws An error if the operation fails for reasons other than authentication.
     */
    private async runWithAuthenticationHandling(
        operation: () => Promise<void>,
    ): Promise<void> {
        try {
            await operation();
        } catch (error) {
            if (error instanceof HttpErrorResponse && error.status === 401) {
                this.authService.clearCurrentUser();
            }

            throw error;
        }
    }

    /**
     * Requires that a user is currently authenticated.
     *
     * @returns The currently authenticated user.
     * @throws An error if no user is currently authenticated.
     */
    private requireAuthenticatedUser(): User {
        const user = this.authService.currentUser();

        if (!user) {
            throw new Error(
                'An authenticated user is required to synchronize sessions',
            );
        }

        return user;
    }

    /**
     * Checks if the session is owned by another user.
     *
     * @param session The session to check ownership for.
     * @param user The currently authenticated user.
     * @returns `true` if the session is owned by another user, `false` otherwise.
     */
    private isOwnedByAnotherUser(session: SessionModel, user: User): boolean {
        return (
            session.sync_owner_id !== null && session.sync_owner_id !== user.id
        );
    }

    /**
     * Requires that the session is not owned by another user.
     *
     * @param session The session to check ownership for.
     * @param user The currently authenticated user.
     * @throws An error if the session is owned by another user.
     */
    private requireCompatibleOwner(session: SessionModel, user: User): void {
        if (this.isOwnedByAnotherUser(session, user)) {
            throw new Error(
                `Session ${session.id} is synchronized with another account`,
            );
        }
    }

    /**
     * Requires that the session is currently synchronized remotely.
     *
     * @param session The session to check if it is synchronized remotely.
     * @throws An error if the session is not synchronized remotely.
     */
    private requireSynchronizedSession(session: SessionModel): void {
        if (!session.is_synced) {
            throw new Error(`Session ${session.id} is not synchronized`);
        }
    }

    /**
     * Recognizes an idempotent deletion retry for a session known to belong to
     * the current user. Other not-found responses remain ownership conflicts.
     *
     * @param error The error received from the API.
     * @param session The session that was attempted to be deleted.
     * @param user The currently authenticated user.
     * @returns `true` if the error indicates that the session was not found but
     * is owned by the current user, `false` otherwise.
     */
    private isOwnedSessionNotFound(
        error: unknown,
        session: SessionModel,
        user: User,
    ): boolean {
        if (
            !(error instanceof HttpErrorResponse) ||
            error.status !== 404 ||
            session.sync_owner_id !== user.id
        ) {
            return false;
        }

        const apiError = error.error as ApiError | undefined;
        return apiError?.error?.code === 'SESSION_NOT_FOUND';
    }

    /**
     * Compares two strings lexicographically.
     */
    private compareStrings(left: string, right: string): number {
        if (left < right) {
            return -1;
        }

        return left > right ? 1 : 0;
    }
}
