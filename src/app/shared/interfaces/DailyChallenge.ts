export enum ChallengeType {
    lap = 'lap',
    validLap = 'lap-valid',
    time = 'time',
    skillScore = 'skill-score',
    consistency = 'consistency',
}

export interface DailyChallenge {
    id: string;
    name: string;
    description: string;
    type: ChallengeType;
    layoutId?: string;
    targetValue: number;
    currentValue: number;
    lastUpdatedAt?: string;
}
