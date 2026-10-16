export interface SessionManifest {
    id: string;
    gameId: string;
    layoutId: string;
    carId: string;
    status: string;
    sessionType: string;
    startedAt: string;
    endedAt: string;
    metadataHash: string;
    isPublic: boolean;
}

export interface SessionApiAnalysisMetric {
    metrics_type: string;
    value: number;
    raw_value: number | null;
    unit: string | null;
    confidence: number;
    sample_count: number;
}

export interface SessionApiAnalysisFeedback {
    feedback_type: string;
    message: string;
    corner: number | null;
    severity: string | null;
    confidence: number;
    estimated_time_loss: number | null;
    evidence: string | null;
    supporting_lap_ids: string[];
    track_position_start: number | null;
    track_position_end: number | null;
}

export interface SessionApiLap {
    id: string;
    lapNumber: number;
    lapTime: number;
    sector1Time: number;
    sector2Time: number;
    sector3Time: number;
    isValid: boolean;
    setupId: string | null;
    trackConditions: string;
    weather: string;
    airTemperature: number;
    trackTemperature: number;
    gripLevel: string;
    rubberLevel: number;
    windSpeed: number;
    windDirection: string;
}

export interface SessionCanonicalMetadata {
    id: string;
    gameId: string;
    layoutId: string;
    carId: string;
    status: string;
    length: number;
    sessionType: string;
    isOnline: boolean;
    startedAt: string;
    endedAt: string;
    conditions: string;
    averageTemperature: number;
    analysisStatus: string;
    analysisGeneratedAt: string | null;
    referenceLapId: string | null;
    analysisMetrics: SessionApiAnalysisMetric[];
    analysisFeedback: SessionApiAnalysisFeedback[];
    laps: SessionApiLap[];
}

export interface SessionUpsertRequest extends SessionCanonicalMetadata {
    metadataHash: string;
    isPublic: boolean;
}

export type SessionSyncStatus = 'created' | 'updated' | 'unchanged';

export interface SessionSyncResult {
    id: string;
    status: SessionSyncStatus;
    metadataHash: string;
    isPublic: boolean;
}

export interface SessionSyncResponse {
    results: SessionSyncResult[];
}

export interface SessionVisibilityRequest {
    isPublic: boolean;
}

export interface SessionVisibilityResponse {
    id: string;
    isPublic: boolean;
}

export interface SessionDeleteResult {
    id: string;
    status: 'deleted';
}

export interface SessionDeleteResponse {
    results: SessionDeleteResult[];
}
