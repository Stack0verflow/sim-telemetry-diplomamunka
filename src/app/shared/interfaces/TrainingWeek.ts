export const TRAINING_WEEK_STATUS = [
    'not started',
    'in progress',
    'finished',
    'cancelled',
] as const;
export type TrainingWeekStatus = (typeof TRAINING_WEEK_STATUS)[number];

export interface TrainingWeek {
    id: string;
    training_id: string;
    week_number: number;
    name: string;
    description?: string;
    ai_objective?: string;
    status: TrainingWeekStatus;
    scheduled_start_date: string;
    scheduled_end_date: string;
    last_updated_at?: string;
    started_at?: string;
    ended_at?: string;
}
