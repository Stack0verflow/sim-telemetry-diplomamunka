export interface AnalysisFeedback {
    feedback_type: string;
    message: string;
    corner?: number;
    severity?: string;
    confidence: number;
    estimated_time_loss?: number; // milliseconds
    evidence?: string;
    supporting_lap_ids: string[];
    track_position_start?: number;
    track_position_end?: number;
}

export interface AnalysisFeedbackGroup {
    strengths: AnalysisFeedback[];
    weaknesses: AnalysisFeedback[];
    tips: AnalysisFeedback[];
}
