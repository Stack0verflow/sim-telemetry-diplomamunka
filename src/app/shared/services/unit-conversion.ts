import { Injectable } from '@angular/core';
import { ConvertedUnit, UnitType } from '../types/UnitConversion';
import { User } from './user';

@Injectable({
    providedIn: 'root',
})
export class UnitConversion {
    constructor(private userService: User) {}

    convert(value: number, unitType: UnitType): ConvertedUnit {
        const isImperial = this.userService.getUnitPreference() === 'imperial';

        switch (unitType) {
            case UnitType.TEMPERATURE:
                return {
                    value: isImperial ? (value * 9) / 5 + 32 : value,
                    unit: isImperial ? '°F' : '°C',
                };
            case UnitType.SPEED:
                return {
                    value: isImperial ? value * 0.621371 : value,
                    unit: isImperial ? 'mi/h' : 'km/h',
                };
            case UnitType.WIND:
                return {
                    value: isImperial ? value * 2.236936 : value,
                    unit: isImperial ? 'mi/h' : 'm/s',
                };
            case UnitType.FUEL:
                return {
                    value: isImperial ? value * 2.204623 : value,
                    unit: isImperial ? 'lb' : 'kg',
                };
        }
    }
}
