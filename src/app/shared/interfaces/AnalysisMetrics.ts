export interface AnalysisMetrics {
    metrics_type: string;
    value: number; // normalized value (0-100)
    raw_value?: number; // actual measurement value
    unit?: string;
    confidence: number;
    sample_count: number;
}
