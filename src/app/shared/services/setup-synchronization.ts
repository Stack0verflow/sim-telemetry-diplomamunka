import { HttpErrorResponse } from '@angular/common/http';
import { inject, Injectable } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { ApiError } from '../interfaces/Api';
import { Setup, SetupSyncMetadataUpdate } from '../interfaces/Setup';
import {
    SetupDeleteResponse,
    SetupManifest,
    SetupSyncResponse,
    SetupUpsertRequest,
} from '../interfaces/SetupApi';
import { SetupVisibility, User } from '../interfaces/User';
import { Auth } from './auth';
import { Setup as SetupService } from './setup';

@Injectable({
    providedIn: 'root',
})
export class SetupSynchronization {
    private readonly authService = inject(Auth);
    private readonly setupService = inject(SetupService);

    /**
     * Synchronizes all setups for the authenticated user with the remote API.
     *
     * @param defaultVisibility The default visibility to apply to setups
     * during synchronization.
     */
    async synchronizeAll(defaultVisibility: SetupVisibility): Promise<void> {
        return this.runWithAuthenticationHandling(() =>
            this.synchronizeAllInternal(defaultVisibility),
        );
    }

    /**
     * Synchronizes all setups for the authenticated user with the remote API.
     * This method performs the actual synchronization logic for all setups.
     *
     * @param defaultVisibility The default visibility to apply to setups
     * during synchronization.
     */
    private async synchronizeAllInternal(
        defaultVisibility: SetupVisibility,
    ): Promise<void> {
        const user = this.requireAuthenticatedUser();

        const setups = await this.setupService.getAllSetups();
        const manifests = await firstValueFrom(
            this.setupService.getManifests(),
        );
        const manifestsById = new Map(
            manifests.map((manifest) => [manifest.id, manifest]),
        );

        const requests: SetupUpsertRequest[] = [];
        const metadataUpdates: SetupSyncMetadataUpdate[] = [];

        for (const setup of setups) {
            // skip setups that are excluded from synchronization or owned by another user
            if (setup.sync_excluded || this.isOwnedByAnotherUser(setup, user)) {
                continue;
            }

            const manifest = manifestsById.get(setup.id);
            const isPublic = this.resolveVisibility(
                setup,
                manifest,
                defaultVisibility,
            );
            const metadata = this.synchronizedMetadata(
                setup.id,
                user.id,
                isPublic,
                !setup.is_synced || manifest === undefined,
            );

            // if the setup matches the manifest and is already synchronized,
            // only update the metadata
            if (manifest && this.matchesManifest(setup, manifest, isPublic)) {
                metadataUpdates.push(metadata);
                continue;
            }

            requests.push(
                this.setupService.setupToUpsertRequest(setup, isPublic),
            );
            metadataUpdates.push(metadata);
        }

        // synchronize setups that need to be updated or created remotely
        if (requests.length > 0) {
            const response = await firstValueFrom(
                this.setupService.syncSetups(requests),
            );

            // validate the response from the API to ensure the synchronization was successful
            this.validateSyncResponse(requests, response);
        }

        // update the synchronization metadata for setups that were processed
        if (metadataUpdates.length > 0) {
            await this.setupService.updateSyncMetadata(metadataUpdates);
        }
    }

    /**
     * Synchronizes a single setup with the remote API.
     *
     * @param setup The setup to synchronize with the remote API.
     * @param defaultVisibility The default visibility to apply to the setup
     * during synchronization.
     */
    async synchronizeOne(
        setup: Setup,
        defaultVisibility: SetupVisibility,
    ): Promise<string[]> {
        return this.runWithAuthenticationHandling(() =>
            this.synchronizeOneInternal(setup, defaultVisibility),
        );
    }

    /**
     * Synchronizes a single setup with the remote API.
     * This method performs the actual synchronization logic for a single setup.
     *
     * @param setup The setup to synchronize with the remote API.
     * @param defaultVisibility The default visibility to apply to the setup
     * during synchronization.
     */
    private async synchronizeOneInternal(
        setup: Setup,
        defaultVisibility: SetupVisibility,
    ): Promise<string[]> {
        const user = this.requireAuthenticatedUser();
        this.requireCompatibleOwner(setup, user);

        const manifests = await firstValueFrom(
            this.setupService.getManifests(),
        );
        const manifest = manifests.find((item) => item.id === setup.id);
        const isPublic = this.resolveVisibility(
            setup,
            manifest,
            defaultVisibility,
        );

        // upsert the given setup to the API
        const request = this.setupService.setupToUpsertRequest(setup, isPublic);
        const response = await firstValueFrom(
            this.setupService.upsertSetup(request),
        );

        // validate the response from the API to ensure the synchronization was successful
        this.validateSyncResponse([request], response);

        // update the synchronization metadata for the processed setup
        return this.setupService.updateSyncMetadata([
            this.synchronizedMetadata(
                setup.id,
                user.id,
                isPublic,
                !setup.is_synced || manifest === undefined,
            ),
        ]);
    }

    /**
     * Removes a setup from the remote API. If the deletion is successful, this also sets
     * this setup excluded from future synchronizations (except manual single upserts).
     *
     * @param setup The setup to remove from the remote API.
     */
    async removeRemote(setup: Setup): Promise<void> {
        return this.runWithAuthenticationHandling(() =>
            this.removeRemoteInternal(setup),
        );
    }

    /**
     * Removes a setup from the remote API. If the deletion is successful, this also sets
     * this setup excluded from future synchronizations (except manual single upserts).
     * This method performs the actual removal logic for a single setup from the remote API.
     *
     * @param setup The setup to remove from the remote API.
     */
    private async removeRemoteInternal(setup: Setup): Promise<void> {
        const user = this.requireAuthenticatedUser();
        this.requireCompatibleOwner(setup, user);

        try {
            const response = await firstValueFrom(
                this.setupService.deleteRemoteSetup(setup.id),
            );

            // validate the response from the API to ensure the deletion was successful
            this.validateDeleteResponse(setup.id, response);
        } catch (error) {
            // only throw the error if it is not a "setup not found" error
            if (!this.isSetupNotFound(error)) {
                throw error;
            }
        }

        // update the synchronization metadata to reflect that the setup has been removed remotely
        await this.setupService.updateSyncMetadata([
            {
                id: setup.id,
                is_synced: false,
                sync_excluded: true,
                sync_owner_id: setup.sync_owner_id ?? user.id,
                server_is_public: setup.server_is_public,
                refresh_dependent_session_links: false,
            },
        ]);
    }

    /**
     * Runs the given operation and handles authentication errors.
     * Clears the current authenticated user if an authentication error occurs.
     *
     * @param operation The operation to run with authentication handling.
     * @returns A promise that resolves when the operation completes.
     * @throws Error if the operation fails for reasons other than authentication.
     */
    private async runWithAuthenticationHandling<T>(
        operation: () => Promise<T>,
    ): Promise<T> {
        try {
            return await operation();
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
     * @throws Error if no user is currently authenticated.
     */
    private requireAuthenticatedUser(): User {
        const user = this.authService.currentUser();

        if (!user) {
            throw new Error(
                'An authenticated user is required to synchronize setups',
            );
        }

        return user;
    }

    /**
     * Checks if the setup is owned by another user.
     *
     * @param setup The setup to check ownership for.
     * @param user The currently authenticated user.
     * @returns `true` if the setup is owned by another user, `false` otherwise.
     */
    private isOwnedByAnotherUser(setup: Setup, user: User): boolean {
        return setup.sync_owner_id !== null && setup.sync_owner_id !== user.id;
    }

    /**
     * Requires that the setup is not owned by another user.
     *
     * @param setup The setup to check ownership for.
     * @param user The currently authenticated user.
     * @throws Error if the setup is owned by another user.
     */
    private requireCompatibleOwner(setup: Setup, user: User): void {
        if (this.isOwnedByAnotherUser(setup, user)) {
            throw new Error(
                `Setup ${setup.id} is synchronized with another account`,
            );
        }
    }

    /**
     * Resolves the visibility of a setup based on the manifest,
     * the setup's current visibility and a default visibility.
     *
     * Determines whether the setup should be public based on the information
     * above.
     *
     * @param setup The setup whose visibility is being resolved.
     * @param manifest The manifest containing the desired visibility.
     * @param defaultVisibility The default visibility to use if neither the manifest
     * nor the setup specify it.
     * @returns `true` if the setup should be public, `false` otherwise.
     */
    private resolveVisibility(
        setup: Setup,
        manifest: SetupManifest | undefined,
        defaultVisibility: SetupVisibility,
    ): boolean {
        return (
            manifest?.isPublic ??
            setup.server_is_public ??
            defaultVisibility === 'public'
        );
    }

    /**
     * Checks if the setup matches the given manifest and visibility.
     *
     * @param setup The setup to check.
     * @param manifest The manifest to compare against.
     * @param isPublic The resolved visibility of the setup.
     * @returns `true` if the setup matches the manifest and visibility,
     * `false` otherwise.
     */
    private matchesManifest(
        setup: Setup,
        manifest: SetupManifest,
        isPublic: boolean,
    ): boolean {
        return (
            setup.id === manifest.id &&
            setup.name === manifest.name &&
            setup.game_id === manifest.gameId &&
            setup.track_id === manifest.trackId &&
            (setup.car_id ?? null) === manifest.carId &&
            setup.conditions === manifest.conditions &&
            setup.values_hash === manifest.valuesHash &&
            setup.last_updated_at === manifest.lastUpdatedAt &&
            isPublic === manifest.isPublic
        );
    }

    /**
     * Creates a `SetupSyncMetadataUpdate` instance for the given setup.
     *
     * @param setupId The ID of the setup.
     * @param userId The ID of the user performing the synchronization.
     * @param isPublic The resolved visibility of the setup.
     * @param refreshDependentSessionLinks Whether sessions referencing this setup
     * should be marked for link repair or not.
     * @returns A `SetupSyncMetadataUpdate` object representing the
     * synchronized metadata.
     */
    private synchronizedMetadata(
        setupId: string,
        userId: string,
        isPublic: boolean,
        refreshDependentSessionLinks: boolean,
    ): SetupSyncMetadataUpdate {
        return {
            id: setupId,
            is_synced: true,
            sync_excluded: false,
            sync_owner_id: userId,
            server_is_public: isPublic,
            refresh_dependent_session_links: refreshDependentSessionLinks,
        };
    }

    /**
     * Validates the response from the API against the
     * original requests.
     *
     * @param requests The list of setup upsert requests that were sent.
     * @param response The response received from the API.
     * @throws An error if the response is invalid or does not match the requests.
     */
    private validateSyncResponse(
        requests: SetupUpsertRequest[],
        response: SetupSyncResponse | null | undefined,
    ): void {
        // validate that the response contains the expected number of results
        if (
            !response ||
            !Array.isArray(response.results) ||
            response.results.length !== requests.length
        ) {
            throw new Error(
                'Setup synchronization returned an invalid result count',
            );
        }

        // validate that each result corresponds to the expected request and has a valid status
        response.results.forEach((result, index) => {
            const request = requests[index];

            if (
                result.id !== request.id ||
                !['created', 'updated', 'unchanged'].includes(result.status)
            ) {
                throw new Error(
                    `Setup synchronization returned an invalid result for ${request.id}`,
                );
            }
        });
    }

    /**
     * Validates the response from the API for a specific setup.
     *
     * @param setupId The ID of the setup that was requested to be deleted.
     * @param response The response received from API.
     * @throws An error if the response is invalid or does not indicate successful deletion.
     */
    private validateDeleteResponse(
        setupId: string,
        response: SetupDeleteResponse | null | undefined,
    ): void {
        if (
            !response ||
            !Array.isArray(response.results) ||
            response.results.length !== 1 ||
            response.results[0].id !== setupId ||
            response.results[0].status !== 'deleted'
        ) {
            throw new Error(
                `Setup deletion returned an invalid result for ${setupId}`,
            );
        }
    }

    /**
     * Determines whether the given error indicates that a setup was not found.
     *
     * @param error The error to check.
     * @returns True if the error indicates that the setup was not found, false otherwise.
     */
    private isSetupNotFound(error: unknown): boolean {
        if (!(error instanceof HttpErrorResponse) || error.status !== 404) {
            return false;
        }

        const apiError = error.error as ApiError | undefined;
        return apiError?.error?.code === 'SETUP_NOT_FOUND';
    }
}
