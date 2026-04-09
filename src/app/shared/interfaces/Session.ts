import { AnalysisFeedback } from './AnalysisFeedback';
import { AnalysisMetrics } from './AnalysisMetrics';
import { Lap } from './Lap';

export interface Session {
    id: string;
    userId: string | null;
    gameId: string;
    layoutId: string;
    carId: string;
    status: string;
    length: number; // milliseconds
    type: string;
    isOnline: boolean;
    startedAt: string;
    endedAt: string;
    conditions: string;
    averageTemperature: number;
    analysisMetrics: AnalysisMetrics[];
    analysisFeedback: AnalysisFeedback[];

    laps: Lap[];
}
