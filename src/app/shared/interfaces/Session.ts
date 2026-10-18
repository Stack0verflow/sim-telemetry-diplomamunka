import { AnalysisFeedback } from './AnalysisFeedback';
import { AnalysisMetrics } from './AnalysisMetrics';
import { Lap } from './Lap';

export interface Session {
    id: string;
    user_id: string | null;
    game_id: string;
    layout_id: string;
    car_id: string;
    status: string;
    length: number; // milliseconds
    session_type: string;
    is_online: boolean;
    started_at: string;
    ended_at: string;
    conditions: string;
    average_temperature: number;
    analysis_status:
        | 'not_started'
        | 'queued'
        | 'running'
        | 'completed'
        | 'failed';
    analysis_generated_at: string | null;
    reference_lap_id: string | null;
    analysis_metrics: AnalysisMetrics[];
    analysis_feedback: AnalysisFeedback[];
    is_synced: boolean;
    sync_excluded: boolean;
    sync_owner_id: string | null;
    server_is_public: boolean | null;
    last_synced_metadata_hash: string | null;
    needs_setup_link_refresh: boolean;

    laps: Lap[];
}

export interface SessionSyncMetadataUpdate {
    id: string;
    is_synced: boolean;
    sync_excluded: boolean;
    sync_owner_id: string | null;
    server_is_public: boolean | null;
    last_synced_metadata_hash: string | null;
    needs_setup_link_refresh: boolean;
}

export interface SessionFinalizedEvent {
    session_id: string;
}

export interface AnalysisStatusChangedEvent {
    session_id: string;
    status: Session['analysis_status'];
}
