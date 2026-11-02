import { AiErrorDetails, AiProvenance } from './Ai';

export type SessionAiAnalysisStatus =
    | 'pending'
    | 'completed'
    | 'failed'
    | 'not_available';

export interface SessionAiCoachingAction {
    priority: number;
    action: string;
    explanation: string;
}

export interface SessionAiAnalysisOutput {
    session_summary: string;
    main_strengths: string[];
    main_weaknesses: string[];
    prioritized_actions: SessionAiCoachingAction[];
}

export interface SessionAiAnalysis {
    session_id: string;
    status: SessionAiAnalysisStatus;
    generation_id: string;
    runtime_request_id: string | null;
    output: SessionAiAnalysisOutput | null;
    error: AiErrorDetails | null;
    provenance: AiProvenance;
}

export interface SessionAiAnalysisStatusEvent {
    session_id: string;
    status: SessionAiAnalysisStatus;
}
