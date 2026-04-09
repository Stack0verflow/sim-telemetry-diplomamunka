export interface TrainingPlan {
    id: string;
    userId: string | null;
    gameId: string;
    name: string;
    description?: string;
    status: string;
    createdAt: string;
    lastUpdatedAt?: string;
    startedAt?: string;
    endedAt?: string;
}
