export interface Game {
    id: string;
    name: string;
    abbreviation: string;
    location?: string;
    is_auto_detected: boolean;
    version?: string;
}
