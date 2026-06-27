import { SetupValueWithoutId } from './SetupValueWithoutId';

export interface Setup {
    id: string;
    name: string;
    user_id: string | null;
    game_id: string;
    track_id: string;
    car_id?: string;
    conditions: string;
    created_at: string;
    last_updated_at: string;
    is_synced: boolean;
    source_path: string;
    values_hash: string;

    values: SetupValueWithoutId[];
}
