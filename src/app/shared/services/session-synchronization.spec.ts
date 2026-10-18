import { HttpErrorResponse } from '@angular/common/http';
import { signal, WritableSignal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { of, throwError } from 'rxjs';
import {
    Session as SessionModel,
    SessionSyncMetadataUpdate,
} from '../interfaces/Session';
import {
    SessionManifest,
    SessionSyncResponse,
    SessionUpsertRequest,
} from '../interfaces/SessionApi';
import { User } from '../interfaces/User';
import { Auth } from './auth';
import { Session as SessionService } from './session';
import { SessionSynchronization } from './session-synchronization';

describe('SessionSynchronization', () => {
    let service: SessionSynchronization;
    let authService: jasmine.SpyObj<Auth>;
    let sessionService: jasmine.SpyObj<SessionService>;
    let currentUserState: WritableSignal<User | null>;

    const authenticatedUser: User = {
        id: 'user-a',
        username: 'Driver',
        email: 'driver@example.com',
        createdAt: '2026-10-01T10:00:00Z',
        updatedAt: '2026-10-01T10:00:00Z',
    };

    /**
     * Returns a deterministic UUID string for the given index.
     */
    function idFor(index: number): string {
        return `00000000-0000-0000-0000-${index.toString().padStart(12, '0')}`;
    }

    /**
     * Returns a canonical UUID string for the given value.
     */
    function canonicalUuid(value: string): string {
        const compact = value.replaceAll('-', '').toLowerCase();

        return [
            compact.slice(0, 8),
            compact.slice(8, 12),
            compact.slice(12, 16),
            compact.slice(16, 20),
            compact.slice(20),
        ].join('-');
    }

    /**
     * Returns a deterministic hash string for the given session ID.
     */
    function hashFor(id: string): string {
        return canonicalUuid(id).replaceAll('-', '').padStart(64, '0');
    }

    /**
     * Creates a session object with default values and optional overrides.
     */
    function makeSession(
        index = 1,
        overrides: Partial<SessionModel> = {},
    ): SessionModel {
        return {
            id: idFor(index),
            user_id: null,
            game_id: idFor(10_001),
            layout_id: idFor(10_002),
            car_id: 'example_car',
            status: 'completed',
            length: 3_600_000,
            session_type: 'practice',
            is_online: false,
            started_at: '2026-10-12T16:00:00Z',
            ended_at: '2026-10-12T17:00:00Z',
            conditions: 'dry',
            average_temperature: 24.5,
            analysis_status: 'completed',
            analysis_generated_at: '2026-10-12T17:01:00Z',
            reference_lap_id: null,
            analysis_metrics: [],
            analysis_feedback: [],
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            last_synced_metadata_hash: null,
            needs_setup_link_refresh: false,
            laps: [],
            ...overrides,
        };
    }

    /**
     * Creates a `SessionUpsertRequest` from a session object and the visibility flag.
     */
    function makeRequest(
        session: SessionModel,
        isPublic: boolean,
    ): SessionUpsertRequest {
        const id = canonicalUuid(session.id);

        return {
            id,
            gameId: canonicalUuid(session.game_id),
            layoutId: canonicalUuid(session.layout_id),
            carId: session.car_id,
            status: session.status,
            length: session.length,
            sessionType: session.session_type,
            isOnline: session.is_online,
            startedAt: session.started_at,
            endedAt: session.ended_at,
            conditions: session.conditions,
            averageTemperature: session.average_temperature,
            analysisStatus: session.analysis_status,
            analysisGeneratedAt: session.analysis_generated_at,
            referenceLapId: session.reference_lap_id,
            analysisMetrics: [],
            analysisFeedback: [],
            laps: [],
            metadataHash: hashFor(id),
            isPublic,
        };
    }

    /**
     * Creates a session manifest from a session object and optional overrides.
     */
    function makeManifest(
        session: SessionModel,
        overrides: Partial<SessionManifest> = {},
    ): SessionManifest {
        const request = makeRequest(session, false);

        return {
            id: request.id,
            gameId: request.gameId,
            layoutId: request.layoutId,
            carId: request.carId,
            status: request.status,
            sessionType: request.sessionType,
            startedAt: request.startedAt,
            endedAt: request.endedAt,
            metadataHash: request.metadataHash,
            isPublic: request.isPublic,
            ...overrides,
        };
    }

    /**
     * Creates a session synchronization response for the given requests.
     */
    function makeSyncResponse(
        requests: SessionUpsertRequest[],
    ): SessionSyncResponse {
        return {
            results: requests.map((request) => ({
                id: request.id,
                status: 'updated',
                metadataHash: request.metadataHash,
                isPublic: request.isPublic,
            })),
        };
    }

    /**
     * Creates the expected synchronization metadata for a session object and
     * the visibility flag.
     */
    function makeExpectedMetadata(
        session: SessionModel,
        isPublic: boolean,
    ): SessionSyncMetadataUpdate {
        return {
            id: session.id,
            is_synced: true,
            sync_excluded: false,
            sync_owner_id: authenticatedUser.id,
            server_is_public: isPublic,
            last_synced_metadata_hash: hashFor(session.id),
            needs_setup_link_refresh: false,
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
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
            'getSessionById',
            'updateSyncMetadata',
            'getManifests',
            'syncSessions',
            'upsertSession',
            'sessionToUpsertRequest',
        ]);

        const defaultSession = makeSession();
        sessionService.getAllSessions.and.resolveTo([]);
        sessionService.getSessionById.and.resolveTo(defaultSession);
        sessionService.updateSyncMetadata.and.resolveTo();
        sessionService.getManifests.and.returnValue(of([]));
        sessionService.sessionToUpsertRequest.and.callFake(
            async (session, isPublic) => makeRequest(session, isPublic),
        );
        sessionService.syncSessions.and.callFake((requests) =>
            of(makeSyncResponse(requests)),
        );
        sessionService.upsertSession.and.callFake((request) =>
            of(makeSyncResponse([request])),
        );

        TestBed.configureTestingModule({
            providers: [
                { provide: Auth, useValue: authService },
                { provide: SessionService, useValue: sessionService },
            ],
        });
        service = TestBed.inject(SessionSynchronization);
    });

    it('rejects bulk and single synchronization before local work when unauthenticated', async () => {
        currentUserState.set(null);
        const errorMessage =
            'An authenticated user is required to synchronize sessions';

        await expectAsync(
            service.synchronizeAll('private'),
        ).toBeRejectedWithError(errorMessage);
        await expectAsync(
            service.synchronizeOne(idFor(1), 'private'),
        ).toBeRejectedWithError(errorMessage);
        await expectAsync(
            service.synchronizeSetupLinks([idFor(1)], 'private'),
        ).toBeRejectedWithError(errorMessage);

        expect(sessionService.getAllSessions).not.toHaveBeenCalled();
        expect(sessionService.getSessionById).not.toHaveBeenCalled();
        expect(sessionService.getManifests).not.toHaveBeenCalled();
    });

    it('clears stale authentication on HTTP 401 and preserves it for other failures', async () => {
        const unauthorized = new HttpErrorResponse({ status: 401 });
        sessionService.getManifests.and.returnValue(
            throwError(() => unauthorized),
        );

        await expectAsync(service.synchronizeAll('private')).toBeRejectedWith(
            unauthorized,
        );

        expect(authService.clearCurrentUser).toHaveBeenCalledOnceWith();
        expect(currentUserState()).toBeNull();

        currentUserState.set(authenticatedUser);
        authService.clearCurrentUser.calls.reset();

        const serverError = new HttpErrorResponse({ status: 500 });
        sessionService.getManifests.and.returnValue(of([]));
        sessionService.upsertSession.and.returnValue(
            throwError(() => serverError),
        );

        await expectAsync(
            service.synchronizeOne(idFor(1), 'private'),
        ).toBeRejectedWith(serverError);

        expect(authService.clearCurrentUser).not.toHaveBeenCalled();
        expect(currentUserState()).toBe(authenticatedUser);
        expect(sessionService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('filters bulk sessions, resolves visibility and repairs matching metadata', async () => {
        const matching = makeSession(5, { server_is_public: false });
        const missingStoredPrivate = makeSession(4, {
            server_is_public: false,
        });
        const missingDefaultPublic = makeSession(3);
        const differing = makeSession(2, { server_is_public: false });
        const setupRepair = makeSession(1, {
            server_is_public: true,
            needs_setup_link_refresh: true,
        });
        const excluded = makeSession(6, { sync_excluded: true });
        const foreignOwned = makeSession(7, { sync_owner_id: 'user-b' });
        const remoteOnly = makeSession(8);

        sessionService.getAllSessions.and.resolveTo([
            matching,
            missingStoredPrivate,
            missingDefaultPublic,
            differing,
            setupRepair,
            excluded,
            foreignOwned,
        ]);
        sessionService.getManifests.and.returnValue(
            of([
                makeManifest(matching, { isPublic: true }),
                makeManifest(differing, {
                    metadataHash: 'f'.repeat(64),
                    isPublic: true,
                }),
                makeManifest(setupRepair, { isPublic: false }),
                makeManifest(remoteOnly),
            ]),
        );

        await service.synchronizeAll('public');

        const convertedSessions = sessionService.sessionToUpsertRequest.calls
            .allArgs()
            .map(([session]) => session.id);
        expect(convertedSessions).toEqual([
            matching.id,
            missingStoredPrivate.id,
            missingDefaultPublic.id,
            differing.id,
            setupRepair.id,
        ]);

        const requests = sessionService.syncSessions.calls.first().args[0];
        expect(
            requests.map((request) => ({
                id: request.id,
                isPublic: request.isPublic,
            })),
        ).toEqual([
            { id: setupRepair.id, isPublic: false },
            { id: differing.id, isPublic: true },
            { id: missingDefaultPublic.id, isPublic: true },
            { id: missingStoredPrivate.id, isPublic: false },
        ]);

        expect(sessionService.updateSyncMetadata).toHaveBeenCalledTimes(2);
        expect(sessionService.updateSyncMetadata.calls.first().args[0]).toEqual(
            [makeExpectedMetadata(matching, true)],
        );
        expect(
            sessionService.updateSyncMetadata.calls.mostRecent().args[0],
        ).toEqual([
            makeExpectedMetadata(setupRepair, false),
            makeExpectedMetadata(differing, true),
            makeExpectedMetadata(missingDefaultPublic, true),
            makeExpectedMetadata(missingStoredPrivate, false),
        ]);
    });

    it('synchronizes only eligible selected sessions for setup-link repair', async () => {
        const selected = makeSession(1, {
            needs_setup_link_refresh: true,
        });
        const excluded = makeSession(2, {
            sync_excluded: true,
            needs_setup_link_refresh: true,
        });
        const foreignOwned = makeSession(3, {
            sync_owner_id: 'user-b',
            needs_setup_link_refresh: true,
        });
        const unselected = makeSession(4, {
            needs_setup_link_refresh: true,
        });

        sessionService.getAllSessions.and.resolveTo([
            unselected,
            foreignOwned,
            excluded,
            selected,
        ]);
        sessionService.getManifests.and.returnValue(
            of([
                makeManifest(selected),
                makeManifest(excluded),
                makeManifest(foreignOwned),
                makeManifest(unselected),
            ]),
        );

        await service.synchronizeSetupLinks(
            [selected.id, excluded.id, selected.id, foreignOwned.id, idFor(99)],
            'private',
        );

        expect(
            sessionService.sessionToUpsertRequest.calls
                .allArgs()
                .map(([session]) => session.id),
        ).toEqual([selected.id]);
        expect(sessionService.syncSessions).toHaveBeenCalledOnceWith([
            makeRequest(selected, false),
        ]);
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            makeExpectedMetadata(selected, false),
        ]);
    });

    it('persists completed setup-link batches and leaves a failed batch pending', async () => {
        const sessions = Array.from({ length: 51 }, (_, index) =>
            makeSession(index + 1, {
                needs_setup_link_refresh: true,
            }),
        );
        const error = new Error('Server unavailable');
        let batchNumber = 0;

        sessionService.getAllSessions.and.resolveTo(sessions);
        sessionService.syncSessions.and.callFake((requests) => {
            batchNumber++;
            return batchNumber === 1
                ? of(makeSyncResponse(requests))
                : throwError(() => error);
        });

        await expectAsync(
            service.synchronizeSetupLinks(
                sessions.map((session) => session.id),
                'private',
            ),
        ).toBeRejectedWith(error);

        expect(sessionService.syncSessions).toHaveBeenCalledTimes(2);
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith(
            sessions
                .slice(0, 50)
                .map((session) => makeExpectedMetadata(session, false)),
        );
        expect(
            sessionService.updateSyncMetadata.calls
                .allArgs()
                .flatMap(([updates]) => updates)
                .some((update) => update.id === sessions[50].id),
        ).toBeFalse();
    });

    it('repairs matching bulk metadata without uploading', async () => {
        const session = makeSession(1, {
            is_synced: false,
            sync_owner_id: null,
            server_is_public: null,
            last_synced_metadata_hash: null,
        });
        sessionService.getAllSessions.and.resolveTo([session]);
        sessionService.getManifests.and.returnValue(
            of([makeManifest(session, { isPublic: false })]),
        );

        await service.synchronizeAll('public');

        expect(sessionService.syncSessions).not.toHaveBeenCalled();
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            makeExpectedMetadata(session, false),
        ]);
    });

    it('looks manifests up by canonical ID while retaining the original local ID', async () => {
        const canonicalId = idFor(9);
        const localId = canonicalId.replaceAll('-', '').toUpperCase();
        const session = makeSession(9, { id: localId });
        sessionService.getAllSessions.and.resolveTo([session]);
        sessionService.getManifests.and.returnValue(
            of([
                makeManifest(session, {
                    id: canonicalId,
                    isPublic: true,
                }),
            ]),
        );

        await service.synchronizeAll('private');

        expect(sessionService.syncSessions).not.toHaveBeenCalled();
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            makeExpectedMetadata(session, true),
        ]);
    });

    it('rejects duplicate canonical session IDs before uploading or changing metadata', async () => {
        const canonicalId = idFor(9);
        const first = makeSession(9, { id: canonicalId });
        const second = makeSession(10, {
            id: canonicalId.replaceAll('-', '').toUpperCase(),
        });
        sessionService.getAllSessions.and.resolveTo([first, second]);

        await expectAsync(
            service.synchronizeAll('private'),
        ).toBeRejectedWithError(
            `Session synchronization contains duplicate canonical ID ${canonicalId}`,
        );

        expect(sessionService.syncSessions).not.toHaveBeenCalled();
        expect(sessionService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('stops before uploading when canonicalization fails', async () => {
        const error = new Error('Invalid local session');
        sessionService.getAllSessions.and.resolveTo([makeSession(1)]);
        sessionService.sessionToUpsertRequest.and.rejectWith(error);

        await expectAsync(service.synchronizeAll('private')).toBeRejectedWith(
            error,
        );

        expect(sessionService.syncSessions).not.toHaveBeenCalled();
        expect(sessionService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('uploads deterministic batches of no more than 50 and persists each batch', async () => {
        const sessions = Array.from({ length: 101 }, (_, index) =>
            makeSession(101 - index),
        );
        sessionService.getAllSessions.and.resolveTo(sessions);

        await service.synchronizeAll('private');

        expect(sessionService.syncSessions).toHaveBeenCalledTimes(3);
        expect(
            sessionService.syncSessions.calls
                .allArgs()
                .map(([batch]) => batch.map((request) => request.id)),
        ).toEqual([
            Array.from({ length: 50 }, (_, index) => idFor(index + 1)),
            Array.from({ length: 50 }, (_, index) => idFor(index + 51)),
            [idFor(101)],
        ]);
        expect(
            sessionService.updateSyncMetadata.calls
                .allArgs()
                .map(([updates]) => updates.length),
        ).toEqual([50, 50, 1]);
    });

    it('keeps completed batch metadata and stops when a later batch fails', async () => {
        const sessions = Array.from({ length: 51 }, (_, index) =>
            makeSession(index + 1),
        );
        const error = new Error('Server unavailable');
        let batchNumber = 0;
        sessionService.getAllSessions.and.resolveTo(sessions);
        sessionService.syncSessions.and.callFake((requests) => {
            batchNumber++;
            return batchNumber === 1
                ? of(makeSyncResponse(requests))
                : throwError(() => error);
        });

        await expectAsync(service.synchronizeAll('private')).toBeRejectedWith(
            error,
        );

        expect(sessionService.syncSessions).toHaveBeenCalledTimes(2);
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledTimes(1);
        expect(
            sessionService.updateSyncMetadata.calls
                .first()
                .args[0].map((update) => update.id),
        ).toEqual(Array.from({ length: 50 }, (_, index) => idFor(index + 1)));
    });

    it('stops before the next batch when metadata persistence fails', async () => {
        const sessions = Array.from({ length: 51 }, (_, index) =>
            makeSession(index + 1),
        );
        const error = new Error('Local metadata update failed');
        sessionService.getAllSessions.and.resolveTo(sessions);
        sessionService.updateSyncMetadata.and.rejectWith(error);

        await expectAsync(service.synchronizeAll('private')).toBeRejectedWith(
            error,
        );

        expect(sessionService.syncSessions).toHaveBeenCalledTimes(1);
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledTimes(1);
    });

    it('rejects malformed bulk results without persisting the affected batch', async () => {
        const sessions = [makeSession(1), makeSession(2)];
        sessionService.getAllSessions.and.resolveTo(sessions);

        const invalidResponses: Array<{
            name: string;
            response: (requests: SessionUpsertRequest[]) => unknown;
            expectedMessage: string;
        }> = [
            {
                name: 'count',
                response: () => ({ results: [] }),
                expectedMessage:
                    'Session synchronization returned an invalid result count',
            },
            {
                name: 'order',
                response: (requests) => ({
                    results: makeSyncResponse(requests).results.reverse(),
                }),
                expectedMessage: `Session synchronization returned an invalid result for ${idFor(1)}`,
            },
            {
                name: 'id',
                response: (requests) => {
                    const response = makeSyncResponse(requests);
                    response.results[0].id = idFor(99);
                    return response;
                },
                expectedMessage: `Session synchronization returned an invalid result for ${idFor(1)}`,
            },
            {
                name: 'status',
                response: (requests) => {
                    const response = makeSyncResponse(requests) as unknown as {
                        results: Array<Record<string, unknown>>;
                    };
                    response.results[0]['status'] = 'deleted';
                    return response;
                },
                expectedMessage: `Session synchronization returned an invalid result for ${idFor(1)}`,
            },
            {
                name: 'hash',
                response: (requests) => {
                    const response = makeSyncResponse(requests);
                    response.results[0].metadataHash = 'f'.repeat(64);
                    return response;
                },
                expectedMessage: `Session synchronization returned an invalid result for ${idFor(1)}`,
            },
            {
                name: 'visibility',
                response: (requests) => {
                    const response = makeSyncResponse(requests);
                    response.results[0].isPublic = true;
                    return response;
                },
                expectedMessage: `Session synchronization returned an invalid result for ${idFor(1)}`,
            },
        ];

        for (const invalid of invalidResponses) {
            sessionService.syncSessions.and.callFake((requests) =>
                of(invalid.response(requests) as SessionSyncResponse),
            );

            await expectAsync(service.synchronizeAll('private'))
                .withContext(invalid.name)
                .toBeRejectedWithError(invalid.expectedMessage);

            expect(sessionService.updateSyncMetadata)
                .withContext(invalid.name)
                .not.toHaveBeenCalled();

            sessionService.syncSessions.calls.reset();
            sessionService.updateSyncMetadata.calls.reset();
        }
    });

    it('repairs one matching excluded session without uploading', async () => {
        const session = makeSession(1, {
            sync_excluded: true,
            server_is_public: false,
        });
        sessionService.getSessionById.and.resolveTo(session);
        sessionService.getManifests.and.returnValue(
            of([makeManifest(session, { isPublic: true })]),
        );

        await service.synchronizeOne(session.id, 'private');

        expect(sessionService.getSessionById).toHaveBeenCalledOnceWith(
            session.id,
        );
        expect(sessionService.upsertSession).not.toHaveBeenCalled();
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            makeExpectedMetadata(session, true),
        ]);
    });

    it('automatically upserts one eligible session through the shared single-session flow', async () => {
        const session = makeSession(1, { server_is_public: true });
        sessionService.getSessionById.and.resolveTo(session);

        await service.synchronizeOneAutomatically(session.id, 'private');

        const request = makeRequest(session, true);
        expect(sessionService.getSessionById).toHaveBeenCalledOnceWith(
            session.id,
        );
        expect(sessionService.upsertSession).toHaveBeenCalledOnceWith(request);
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            makeExpectedMetadata(session, true),
        ]);
    });

    it('automatically repairs matching session metadata without uploading', async () => {
        const session = makeSession(1, { server_is_public: false });
        sessionService.getSessionById.and.resolveTo(session);
        sessionService.getManifests.and.returnValue(
            of([makeManifest(session, { isPublic: true })]),
        );

        await service.synchronizeOneAutomatically(session.id, 'private');

        expect(sessionService.upsertSession).not.toHaveBeenCalled();
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            makeExpectedMetadata(session, true),
        ]);
    });

    it('silently skips excluded and foreign-owned sessions during automatic synchronization', async () => {
        const ineligibleSessions = [
            makeSession(1, { sync_excluded: true }),
            makeSession(2, { sync_owner_id: 'user-b' }),
        ];

        for (const session of ineligibleSessions) {
            sessionService.getSessionById.and.resolveTo(session);

            await expectAsync(
                service.synchronizeOneAutomatically(session.id, 'private'),
            ).toBeResolved();

            expect(sessionService.getManifests).not.toHaveBeenCalled();
            expect(
                sessionService.sessionToUpsertRequest,
            ).not.toHaveBeenCalled();
            expect(sessionService.upsertSession).not.toHaveBeenCalled();
            expect(sessionService.updateSyncMetadata).not.toHaveBeenCalled();

            sessionService.getSessionById.calls.reset();
        }
    });

    it('silently skips automatic synchronization if authentication disappears in the queue', async () => {
        let resolveSnapshot!: (sessions: SessionModel[]) => void;
        const pendingSnapshot = new Promise<SessionModel[]>((resolve) => {
            resolveSnapshot = resolve;
        });
        const session = makeSession(1);
        sessionService.getAllSessions.and.returnValue(pendingSnapshot);

        const bulk = service.synchronizeAll('private');
        const automatic = service.synchronizeOneAutomatically(
            session.id,
            'private',
        );
        await Promise.resolve();

        currentUserState.set(null);
        resolveSnapshot([]);

        await bulk;
        await expectAsync(automatic).toBeResolved();

        expect(sessionService.getSessionById).not.toHaveBeenCalled();
        expect(sessionService.upsertSession).not.toHaveBeenCalled();
    });

    it('upserts one session when setup-link repair is pending', async () => {
        const session = makeSession(1, {
            needs_setup_link_refresh: true,
            server_is_public: true,
        });
        sessionService.getSessionById.and.resolveTo(session);
        sessionService.getManifests.and.returnValue(
            of([makeManifest(session, { isPublic: false })]),
        );

        await service.synchronizeOne(session.id, 'public');

        const request = makeRequest(session, false);
        expect(sessionService.upsertSession).toHaveBeenCalledOnceWith(request);
        expect(sessionService.updateSyncMetadata).toHaveBeenCalledOnceWith([
            makeExpectedMetadata(session, false),
        ]);
    });

    it('rejects a malformed single-session response without changing metadata', async () => {
        const session = makeSession(1);
        sessionService.getSessionById.and.resolveTo(session);
        sessionService.upsertSession.and.returnValue(of({ results: [] }));

        await expectAsync(
            service.synchronizeOne(session.id, 'private'),
        ).toBeRejectedWithError(
            'Session synchronization returned an invalid result count',
        );

        expect(sessionService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('rejects a single session owned by another account before remote work', async () => {
        const session = makeSession(1, { sync_owner_id: 'user-b' });
        sessionService.getSessionById.and.resolveTo(session);

        await expectAsync(
            service.synchronizeOne(session.id, 'private'),
        ).toBeRejectedWithError(
            `Session ${session.id} is synchronized with another account`,
        );

        expect(sessionService.getManifests).not.toHaveBeenCalled();
        expect(sessionService.upsertSession).not.toHaveBeenCalled();
        expect(sessionService.updateSyncMetadata).not.toHaveBeenCalled();
    });

    it('serializes overlapping bulk and single synchronization operations', async () => {
        let resolveSnapshot!: (sessions: SessionModel[]) => void;
        const pendingSnapshot = new Promise<SessionModel[]>((resolve) => {
            resolveSnapshot = resolve;
        });
        const session = makeSession(1);
        sessionService.getAllSessions.and.returnValue(pendingSnapshot);
        sessionService.getSessionById.and.resolveTo(session);

        const bulk = service.synchronizeAll('private');
        const single = service.synchronizeOne(session.id, 'private');
        await Promise.resolve();

        expect(sessionService.getAllSessions).toHaveBeenCalledTimes(1);
        expect(sessionService.getSessionById).not.toHaveBeenCalled();

        resolveSnapshot([]);
        await bulk;
        await single;

        expect(sessionService.getSessionById).toHaveBeenCalledOnceWith(
            session.id,
        );
    });

    it('serializes setup-link repair with other synchronization operations', async () => {
        let resolveSession!: (session: SessionModel) => void;
        const pendingSession = new Promise<SessionModel>((resolve) => {
            resolveSession = resolve;
        });
        const firstSession = makeSession(1);
        const repairSession = makeSession(2, {
            needs_setup_link_refresh: true,
        });

        sessionService.getSessionById.and.returnValue(pendingSession);
        sessionService.getAllSessions.and.resolveTo([repairSession]);

        const single = service.synchronizeOne(firstSession.id, 'private');
        const repair = service.synchronizeSetupLinks(
            [repairSession.id],
            'private',
        );

        await Promise.resolve();

        expect(sessionService.getSessionById).toHaveBeenCalledTimes(1);
        expect(sessionService.getAllSessions).not.toHaveBeenCalled();

        resolveSession(firstSession);
        await single;
        await repair;

        expect(sessionService.getAllSessions).toHaveBeenCalledTimes(1);
        expect(sessionService.syncSessions).toHaveBeenCalledOnceWith([
            makeRequest(repairSession, false),
        ]);
    });

    it('continues the queue after an earlier operation fails', async () => {
        const error = new Error('Snapshot failed');
        const session = makeSession(1);
        sessionService.getAllSessions.and.rejectWith(error);
        sessionService.getSessionById.and.resolveTo(session);

        const failedBulk = service.synchronizeAll('private');
        const queuedSingle = service.synchronizeOne(session.id, 'private');

        await expectAsync(failedBulk).toBeRejectedWith(error);
        await expectAsync(queuedSingle).toBeResolved();

        expect(sessionService.getSessionById).toHaveBeenCalledOnceWith(
            session.id,
        );
        expect(sessionService.upsertSession).toHaveBeenCalledTimes(1);
    });
});
