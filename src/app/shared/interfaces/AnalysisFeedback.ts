export interface AnalysisFeedback {
    feedback_type: string;
    message: string;
    corner?: number;
    severity?: string;
}

export interface AnalysisFeedbackGroup {
    strengths: AnalysisFeedback[];
    weaknesses: AnalysisFeedback[];
    tips: AnalysisFeedback[];
}
