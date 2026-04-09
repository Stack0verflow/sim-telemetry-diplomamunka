export interface Game {
    id: string;
    name: string;
    abbreviation: string;
    location?: string;
    isAutoDetected: boolean;
    version?: string;
}
