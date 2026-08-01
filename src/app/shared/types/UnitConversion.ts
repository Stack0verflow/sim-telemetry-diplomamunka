export enum UnitType {
    TEMPERATURE = 'temperature',
    SPEED = 'speed',
    WIND = 'wind',
    FUEL = 'fuel',
}

export interface ConvertedUnit {
    value: number;
    unit: string;
}
