export interface TrainingWeek {
    id: string;
    training_id: string;
    week_number: number;
    name: string;
    description?: string;
    status: string;
    last_updated_at?: string;
    started_at?: string;
    ended_at?: string;
}
