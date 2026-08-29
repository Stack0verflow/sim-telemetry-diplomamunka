export interface Workout {
    id: string;
    training_week_id: string;
    order_number: number;
    name: string;
    description?: string;
    duration: number; // minutes
    layout_id?: string;
    status: string;
    last_updated_at?: string;
    started_at?: string;
    ended_at?: string;
}
