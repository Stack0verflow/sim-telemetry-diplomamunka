export type TrackPathSegment = {
    start: number;
    end: number;
};

export type TrackComparisonSegment = TrackPathSegment & {
    winner: 'a' | 'b';
};

export type TrackUsageSegment = TrackPathSegment & {
    value: number;
};

export type TelemetryCheckpoint = {
    position: number;
    elapsed: number;
};
