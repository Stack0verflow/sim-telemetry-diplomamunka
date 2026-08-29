export interface CornerDefinition {
    number: number;
    name: string;
    start: number;
    end: number;
}

export type CornerMapRecord = Record<string, CornerDefinition[]>;

export interface EditableCornerDefinition extends CornerDefinition {
    needsReview?: boolean;
}

export interface TrackMapValueSegment {
    start: number;
    end: number;
    value: number;
}

export interface TrackMapMarker {
    kind: 'braking' | 'full-throttle';
    position: number;
}

export interface AggregatedCornerMapTelemetry {
    speedSegments: TrackMapValueSegment[];
    brakeSegments: TrackMapValueSegment[];
    throttleSegments: TrackMapValueSegment[];
    markers: TrackMapMarker[];
    suggestions: EditableCornerDefinition[];
    fastestLapId: string | null;
    loadedLapCount: number;
}

export type DragBoundary = 'start' | 'end';
