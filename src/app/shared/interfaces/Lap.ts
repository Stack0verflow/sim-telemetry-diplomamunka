export interface Lap {
    id: string;
    sessionId: string;
    lapNumber: number;
    lapTime: number; // milliseconds
    sector1Time: number; // milliseconds
    sector2Time: number; // milliseconds
    sector3Time: number; // milliseconds
    isValid: boolean;
    setupId: string;
    trackConditions: string;
    weather: string;
    airTemperature: number;
    trackTemperature: number;
    gripLevel: string;
    rubberLevel: number;
    windSpeed: number;
    windDirection: string;
}
