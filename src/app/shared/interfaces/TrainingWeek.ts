export interface TrainingWeek {
    id: string;
    trainingId: string;
    weekNumber: number;
    name: string;
    description?: string;
    status: string;
    lastUpdatedAt?: string;
    startedAt?: string;
    endedAt?: string;
}
