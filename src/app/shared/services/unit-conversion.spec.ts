import { TestBed } from '@angular/core/testing';

import { UnitConversion } from './unit-conversion';
import { User } from './user';
import { UnitType } from '../types/UnitConversion';

describe('UnitConversion', () => {
    let service: UnitConversion;
    let userService: jasmine.SpyObj<User>;

    beforeEach(() => {
        userService = jasmine.createSpyObj<User>('User', ['getUnitPreference']);
        TestBed.configureTestingModule({
            providers: [{ provide: User, useValue: userService }],
        });
        service = TestBed.inject(UnitConversion);
    });

    it('preserves metric values and units', () => {
        userService.getUnitPreference.and.returnValue('metric');

        expect(service.convert(20, UnitType.TEMPERATURE)).toEqual({
            value: 20,
            unit: '\u00b0C',
        });
        expect(service.convert(100, UnitType.SPEED)).toEqual({
            value: 100,
            unit: 'km/h',
        });
        expect(service.convert(10, UnitType.WIND)).toEqual({
            value: 10,
            unit: 'm/s',
        });
        expect(service.convert(50, UnitType.FUEL)).toEqual({
            value: 50,
            unit: 'kg',
        });
    });

    it('converts every supported measurement to imperial units', () => {
        userService.getUnitPreference.and.returnValue('imperial');

        expect(service.convert(20, UnitType.TEMPERATURE)).toEqual({
            value: 68,
            unit: '\u00b0F',
        });
        expect(service.convert(100, UnitType.SPEED)).toEqual({
            value: 62.137100000000004,
            unit: 'mi/h',
        });
        expect(service.convert(10, UnitType.WIND)).toEqual({
            value: 22.36936,
            unit: 'mi/h',
        });
        const fuel = service.convert(50, UnitType.FUEL);
        expect(fuel.value).toBeCloseTo(110.23115);
        expect(fuel.unit).toBe('lb');
    });
});
