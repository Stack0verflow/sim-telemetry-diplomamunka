import { HttpErrorResponse } from '@angular/common/http';
import { signal, WritableSignal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { of, throwError } from 'rxjs';
import { Setup as SetupModel } from '../interfaces/Setup';
import {
    SetupManifest,
    SetupSyncResponse,
    SetupUpsertRequest,
} from '../interfaces/SetupApi';
import { User } from '../interfaces/User';
import { Auth } from './auth';
import { Setup as SetupService } from './setup';
import { SetupSynchronization } from './setup-synchronization';

describe('SetupSynchronization', () => {
    let service: SetupSynchronization;
    let authService: jasmine.SpyObj<Auth>;
    let setupService: jasmine.SpyObj<SetupService>;
    let currentUserState: WritableSignal<User | null>;

    const authenticatedUser: User = {
        id: 'user-a',
        username: 'Driver',
        email: 'driver@example.com',
        createdAt: '2026-10-01T10:00:00Z',
        updatedAt: '2026-10-01T10:00:00Z',
    };

    /**
     * Creates a local setup with optional field overrides.
     */
    function makeSetup(overrides: Partial<SetupModel> = {}): SetupModel {
        return {
            id: 'setup-a',
            name: 'Dry race',
            user_id: null,
            game_id: 'game-a',
            track_id: 'track-a',
            car_id: 'car-a',
            conditions: 'dry',
            created_at: '2026-10-01T10:00:00Z',
            last_updated_at: '2026-10-06T14:30:00Z',
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            source_path: 'C:\\setups\\dry.json',
            values_hash: 'hash-a',
            values: [
                {
                    category: 'tyres',
                    key: 'frontLeftPressure',
                    value: 26.5,
                    unit: 'psi',
                },
            ],
            ...overrides,
        };
    }

    /**
     * Creates a remote manifest from a local setup.
     */
    function makeManifest(
        setup: SetupModel,
        overrides: Partial<SetupManifest> = {},
    ): SetupManifest {
        return {
            id: setup.id,
            name: setup.name,
            gameId: setup.game_id,
            trackId: setup.track_id,
            carId: setup.car_id ?? null,
            conditions: setup.conditions,
            valuesHash: setup.values_hash,
            lastUpdatedAt: setup.last_updated_at,
            isPublic: false,
            ...overrides,
        };
    }

    /**
     * Creates the API request produced for a local setup.
     */
    function makeRequest(
        setup: SetupModel,
        isPublic: boolean,
    ): SetupUpsertRequest {
        return {
            id: setup.id,
            name: setup.name,
            gameId: setup.game_id,
            trackId: setup.track_id,
            carId: setup.car_id ?? null,
            conditions: setup.conditions,
            valuesHash: setup.values_hash,
            createdAt: setup.created_at,
            lastUpdatedAt: setup.last_updated_at,
            isPublic,
            values: setup.values.map((value) => ({
                category: value.category,
                key: value.key,
                value: value.value,
                additionalValue: value.additional_value ?? null,
                unit: value.unit ?? null,
            })),
        };
    }

    /**
     * Creates a successful sync response in request order.
     */
    function makeSyncResponse(
        requests: SetupUpsertRequest[],
    ): SetupSyncResponse {
        return {
            results: requests.map((request) => ({
                id: request.id,
                status: 'updated',
                valuesHash: request.valuesHash,
                lastUpdatedAt: request.lastUpdatedAt,
            })),
        };
    }

    beforeEach(() => {
        currentUserState = signal<User | null>(authenticatedUser);
        authService = jasmine.createSpyObj<Auth>('Auth', ['clearCurrentUser'], {
            currentUser: currentUserState.asReadonly(),
        });
        authService.clearCurrentUser.and.callFake(() =>
            currentUserState.set(null),
        );
        setupService = jasmine.createSpyObj<SetupService>('Setup', [
            'getAllSetups',
            'updateSyncMetadata',
            'getManifests',
            'syncSetups',
            'upsertSetup',
            'deleteRemoteSetup',
            'setupToUpsertRequest',
        ]);

        setupService.getAllSetups.and.resolveTo([]);
        setupService.updateSyncMetadata.and.resolveTo([]);
        setupService.getManifests.and.returnValue(of([]));
        setupService.setupToUpsertRequest.and.callFake(makeRequest);
        setupService.syncSetups.and.callFake((requests) =>
            of(makeSyncResponse(requests)),
        );
        setupService.upsertSetup.and.callFake((request) =>
            of(makeSyncResponse([request])),
        );
        setupService.deleteRemoteSetup.and.callFake((setupId) =>
            of({ results: [{ id: setupId, status: 'deleted' }] }),
        );

        TestBed.configureTestingModule({
            providers: [
                { provide: Auth, useValue: authService },
                { provide: SetupService, useValue: setupService },
            ],
        });
        service = TestBed.inject(SetupSynchronization);
    });

    it('rejects every operation before doing work when unauthenticated', async () => {
        currentUserState.set(null);
        const setup = makeSetup();
        const errorMessage =
            'An authenticated user is required to synchronize setups';

        await expectAsync(
            service.synchronizeAll('private'),
        ).toBeRejectedWithError(errorMessage);
        await expectAsync(
            service.synchronizeOne(setup, 'private'),
        ).toBeRejectedWithError(errorMessage);
        await expectAsync(service.removeRemote(setup)).toBeRejectedWithError(
            errorMessage,
        );

        expect(setupService.getAllSetups).not.toHaveBeenCalled();
        expect(setupService.getManifests).not.toHaveBeenCalled();
        expect(setupService.syncSetups).not.toHaveBeenCalled();
        expect(setupService.upsertSetup).not.toHaveBeenCalled();
        expect(setupService.deleteRemoteSetup).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('clears stale authentication and stops each operation on HTTP 401', async () => {
        const unauthorized = () =>
            new HttpErrorResponse({
                status: 401,
                error: {
                    error: {
                        code: 'UNAUTHENTICATED',
                        message: 'Authentication required',
                    },
                },
            });
        const setup = makeSetup();

        setupService.getAllSetups.and.resolveTo([setup]);
        const bulkError = unauthorized();
        setupService.getManifests.and.returnValue(throwError(() => bulkError));
        await expectAsync(service.synchronizeAll('private')).toBeRejectedWith(
            bulkError,
        );

        expect(authService.clearCurrentUser).toHaveBeenCalledTimes(1);
        expect(currentUserState()).toBeNull();
        expect(setupService.syncSetups).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();

        currentUserState.set(authenticatedUser);
        authService.clearCurrentUser.calls.reset();
        const singleError = unauthorized();
        setupService.getManifests.and.returnValue(
            throwError(() => singleError),
        );
        await expectAsync(
            service.synchronizeOne(setup, 'private'),
        ).toBeRejectedWith(singleError);

        expect(authService.clearCurrentUser).toHaveBeenCalledTimes(1);
        expect(currentUserState()).toBeNull();
        expect(setupService.upsertSetup).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();

        currentUserState.set(authenticatedUser);
        authService.clearCurrentUser.calls.reset();
        const deleteError = unauthorized();
        setupService.deleteRemoteSetup.and.returnValue(
            throwError(() => deleteError),
        );
        await expectAsync(service.removeRemote(setup)).toBeRejectedWith(
            deleteError,
        );

        expect(authService.clearCurrentUser).toHaveBeenCalledTimes(1);
        expect(currentUserState()).toBeNull();
        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('preserves authentication and metadata for non-401 HTTP failures', async () => {
        const setup = makeSetup();
        const errors = [
            new HttpErrorResponse({ status: 0 }),
            new HttpErrorResponse({
                status: 400,
                error: {
                    error: {
                        code: 'VALIDATION_ERROR',
                        message: 'Invalid setup',
                    },
                },
            }),
            new HttpErrorResponse({
                status: 403,
                error: {
                    error: {
                        code: 'ORIGIN_NOT_ALLOWED',
                        message: 'Origin not allowed',
                    },
                },
            }),
            new HttpErrorResponse({ status: 500 }),
        ];

        for (const error of errors) {
            setupService.getManifests.and.returnValue(throwError(() => error));

            await expectAsync(
                service.synchronizeOne(setup, 'private'),
            ).toBeRejectedWith(error);

            expect(currentUserState()).toBe(authenticatedUser);
            expect(authService.clearCurrentUser).not.toHaveBeenCalled();
            expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
        }
    });

    it('synchronizes only eligible differing setups and corrects matching metadata', async () => {
        const matching = makeSetup({
            id: 'matching',
            is_synced: false,
            server_is_public: false,
        });
        const missingStoredPrivate = makeSetup({
            id: 'missing-stored-private',
            is_synced: true,
            server_is_public: false,
        });
        const missingDefaultPublic = makeSetup({
            id: 'missing-default-public',
        });
        const differing = makeSetup({
            id: 'differing',
            server_is_public: false,
        });
        const excluded = makeSetup({
            id: 'excluded',
            sync_excluded: true,
        });
        const foreignOwned = makeSetup({
            id: 'foreign',
            sync_owner_id: 'user-b',
        });
        const serverOnly = makeSetup({ id: 'server-only' });

        setupService.getAllSetups.and.resolveTo([
            matching,
            missingStoredPrivate,
            missingDefaultPublic,
            differing,
            excluded,
            foreignOwned,
        ]);
        setupService.getManifests.and.returnValue(
            of([
                makeManifest(matching, { isPublic: true }),
                makeManifest(differing, {
                    name: 'Old name',
                    isPublic: true,
                }),
                makeManifest(serverOnly, { isPublic: true }),
            ]),
        );

        await service.synchronizeAll('public');

        expect(setupService.setupToUpsertRequest).toHaveBeenCalledTimes(3);
        expect(setupService.setupToUpsertRequest).toHaveBeenCalledWith(
            missingStoredPrivate,
            false,
        );
        expect(setupService.setupToUpsertRequest).toHaveBeenCalledWith(
            missingDefaultPublic,
            true,
        );
        expect(setupService.setupToUpsertRequest).toHaveBeenCalledWith(
            differing,
            true,
        );

        const requests = setupService.syncSetups.calls.mostRecent().args[0];
        expect(
            requests.map((request) => ({
                id: request.id,
                isPublic: request.isPublic,
            })),
        ).toEqual([
            { id: missingStoredPrivate.id, isPublic: false },
            { id: missingDefaultPublic.id, isPublic: true },
            { id: differing.id, isPublic: true },
        ]);
        expect(setupService.deleteRemoteSetup).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            {
                id: matching.id,
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: authenticatedUser.id,
                server_is_public: true,
                refresh_dependent_session_links: true,
            },
            {
                id: missingStoredPrivate.id,
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: authenticatedUser.id,
                server_is_public: false,
                refresh_dependent_session_links: true,
            },
            {
                id: missingDefaultPublic.id,
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: authenticatedUser.id,
                server_is_public: true,
                refresh_dependent_session_links: true,
            },
            {
                id: differing.id,
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: authenticatedUser.id,
                server_is_public: true,
                refresh_dependent_session_links: true,
            },
        ]);
    });

    it('updates matching metadata without sending a bulk request', async () => {
        const setup = makeSetup({ server_is_public: null });
        setupService.getAllSetups.and.resolveTo([setup]);
        setupService.getManifests.and.returnValue(
            of([makeManifest(setup, { isPublic: false })]),
        );

        await service.synchronizeAll('public');

        expect(setupService.syncSetups).not.toHaveBeenCalled();
        expect(setupService.setupToUpsertRequest).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            {
                id: setup.id,
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: authenticatedUser.id,
                server_is_public: false,
                refresh_dependent_session_links: true,
            },
        ]);
    });

    it('does not repeatedly refresh session links for an already-confirmed manifest match', async () => {
        const setup = makeSetup({
            is_synced: true,
            server_is_public: false,
        });

        setupService.getAllSetups.and.resolveTo([setup]);
        setupService.getManifests.and.returnValue(of([makeManifest(setup)]));

        await service.synchronizeAll('public');

        expect(setupService.syncSetups).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            {
                id: setup.id,
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: authenticatedUser.id,
                server_is_public: false,
                refresh_dependent_session_links: false,
            },
        ]);
    });

    it('does not persist bulk metadata when the request fails', async () => {
        const error = new Error('Server unavailable');
        setupService.getAllSetups.and.resolveTo([makeSetup()]);
        setupService.syncSetups.and.returnValue(throwError(() => error));

        await expectAsync(service.synchronizeAll('private')).toBeRejectedWith(
            error,
        );

        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('rejects out-of-order bulk results without persisting metadata', async () => {
        const first = makeSetup({ id: 'first' });
        const second = makeSetup({ id: 'second' });
        setupService.getAllSetups.and.resolveTo([first, second]);
        setupService.syncSetups.and.callFake((requests) => {
            const response = makeSyncResponse(requests).results.reverse();
            return of({ results: response });
        });

        await expectAsync(
            service.synchronizeAll('private'),
        ).toBeRejectedWithError(
            `Setup synchronization returned an invalid result for ${first.id}`,
        );

        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('rejects deleted bulk results without persisting metadata', async () => {
        const setup = makeSetup();
        setupService.getAllSetups.and.resolveTo([setup]);
        setupService.syncSetups.and.returnValue(
            of({
                results: [
                    {
                        id: setup.id,
                        status: 'deleted',
                        valuesHash: setup.values_hash,
                        lastUpdatedAt: setup.last_updated_at,
                    },
                ],
            }),
        );

        await expectAsync(
            service.synchronizeAll('private'),
        ).toBeRejectedWithError(
            `Setup synchronization returned an invalid result for ${setup.id}`,
        );

        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('always upserts one setup, preserves remote visibility and clears exclusion', async () => {
        const setup = makeSetup({
            is_synced: false,
            sync_excluded: true,
            sync_owner_id: authenticatedUser.id,
            server_is_public: true,
        });
        setupService.getManifests.and.returnValue(
            of([makeManifest(setup, { isPublic: false })]),
        );

        setupService.updateSyncMetadata.and.resolveTo(['referencing-session']);

        const affectedSessionIds = await service.synchronizeOne(
            setup,
            'public',
        );

        const request = makeRequest(setup, false);
        expect(setupService.upsertSetup).toHaveBeenCalledOnceWith(request);
        expect(setupService.syncSetups).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            {
                id: setup.id,
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: authenticatedUser.id,
                server_is_public: false,
                refresh_dependent_session_links: true,
            },
        ]);
        expect(affectedSessionIds).toEqual(['referencing-session']);
    });

    it('rejects a single setup owned by another account before remote work', async () => {
        const setup = makeSetup({ sync_owner_id: 'user-b' });

        await expectAsync(
            service.synchronizeOne(setup, 'private'),
        ).toBeRejectedWithError(
            `Setup ${setup.id} is synchronized with another account`,
        );

        expect(setupService.getManifests).not.toHaveBeenCalled();
        expect(setupService.upsertSetup).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('does not persist single-sync metadata for a malformed response', async () => {
        const setup = makeSetup();
        setupService.upsertSetup.and.returnValue(of({ results: [] }));

        await expectAsync(
            service.synchronizeOne(setup, 'private'),
        ).toBeRejectedWithError(
            'Setup synchronization returned an invalid result count',
        );

        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('marks a successfully deleted setup as excluded and preserves metadata', async () => {
        const setup = makeSetup({
            sync_owner_id: null,
            server_is_public: true,
        });

        await service.removeRemote(setup);

        expect(setupService.deleteRemoteSetup).toHaveBeenCalledOnceWith(
            setup.id,
        );
        expect(setupService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            {
                id: setup.id,
                is_synced: false,
                sync_excluded: true,
                sync_owner_id: authenticatedUser.id,
                server_is_public: true,
                refresh_dependent_session_links: false,
            },
        ]);
    });

    it('treats SETUP_NOT_FOUND as already removed', async () => {
        const setup = makeSetup({
            sync_owner_id: authenticatedUser.id,
            server_is_public: false,
        });
        setupService.deleteRemoteSetup.and.returnValue(
            throwError(
                () =>
                    new HttpErrorResponse({
                        status: 404,
                        error: {
                            error: {
                                code: 'SETUP_NOT_FOUND',
                                message: 'Setup not found',
                            },
                        },
                    }),
            ),
        );

        await service.removeRemote(setup);

        expect(setupService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            {
                id: setup.id,
                is_synced: false,
                sync_excluded: true,
                sync_owner_id: authenticatedUser.id,
                server_is_public: false,
                refresh_dependent_session_links: false,
            },
        ]);
    });

    it('propagates other delete failures without changing metadata', async () => {
        const setup = makeSetup();
        const error = new HttpErrorResponse({ status: 500 });
        setupService.deleteRemoteSetup.and.returnValue(throwError(() => error));

        await expectAsync(service.removeRemote(setup)).toBeRejectedWith(error);

        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('rejects malformed delete responses without changing metadata', async () => {
        const setup = makeSetup();
        setupService.deleteRemoteSetup.and.returnValue(
            of({ results: [{ id: 'wrong-id', status: 'deleted' }] }),
        );

        await expectAsync(service.removeRemote(setup)).toBeRejectedWithError(
            `Setup deletion returned an invalid result for ${setup.id}`,
        );

        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('rejects removal for a setup owned by another account', async () => {
        const setup = makeSetup({ sync_owner_id: 'user-b' });

        await expectAsync(service.removeRemote(setup)).toBeRejectedWithError(
            `Setup ${setup.id} is synchronized with another account`,
        );

        expect(setupService.deleteRemoteSetup).not.toHaveBeenCalled();
        expect(setupService.updateSyncMetadata).not.toHaveBeenCalled();
    });
});
