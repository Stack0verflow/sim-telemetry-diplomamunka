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
    challenge_type: ChallengeType;
    layout_id?: string;
    target_value: number;
    current_value: number;
    last_updated_at?: string;
}
