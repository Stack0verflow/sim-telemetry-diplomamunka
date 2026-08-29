export interface TrainingPlan {
    id: string;
    user_id: string | null;
    game_id: string;
    name: string;
    description?: string;
    status: string;
    created_at: string;
    last_updated_at?: string;
    started_at?: string;
    ended_at?: string;
}
