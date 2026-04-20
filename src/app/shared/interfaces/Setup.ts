import { SetupValueWithoutId } from './SetupValueWithoutId';

export interface Setup {
    id: string;
    name: string;
    userId: string | null;
    gameId: string;
    trackId: string;
    carId: string;
    conditions: string;
    createdAt: string;
    lastUpdatedAt: string;
    isSynced: boolean;

    values: SetupValueWithoutId[];
}
