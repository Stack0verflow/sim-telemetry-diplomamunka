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

    laps: Lap[];
}
