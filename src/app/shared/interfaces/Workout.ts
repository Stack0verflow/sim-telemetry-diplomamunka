export interface Workout {
    id: string;
    trainingWeekId: string;
    orderNumber: number;
    name: string;
    description?: string;
    duration: number; // minutes
    layoutId?: string;
    status: string;
    lastUpdatedAt?: string;
    startedAt?: string;
    endedAt?: string;
}
