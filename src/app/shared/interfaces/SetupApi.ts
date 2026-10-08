export interface SetupApiValue {
    category: string;
    key: string;
    value: number;
    additionalValue: string | null;
    unit: string | null;
}

export interface SetupManifest {
    id: string;
    name: string;
    gameId: string;
    trackId: string;
    carId: string | null;
    conditions: string;
    valuesHash: string;
    lastUpdatedAt: string;
    isPublic: boolean;
}

export interface SetupUpsertRequest {
    id: string;
    name: string;
    gameId: string;
    trackId: string;
    carId: string | null;
    conditions: string;
    valuesHash: string;
    createdAt: string;
    lastUpdatedAt: string;
    isPublic: boolean;
    values: SetupApiValue[];
}

export type SetupSyncStatus = 'created' | 'updated' | 'unchanged' | 'deleted';

export interface SetupSyncResult {
    id: string;
    status: SetupSyncStatus;
    valuesHash: string;
    lastUpdatedAt: string;
}

export interface SetupSyncResponse {
    results: SetupSyncResult[];
}

export interface SetupDeleteResult {
    id: string;
    status: 'deleted';
}

export interface SetupDeleteResponse {
    results: SetupDeleteResult[];
}
