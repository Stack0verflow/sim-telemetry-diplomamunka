import { SessionCard } from './session-card';
import { Lap } from '../../interfaces/Lap';
import { Session } from '../../interfaces/Session';
import { Common } from '../../services/common';
import { UnitConversion } from '../../services/unit-conversion';
import { UnitType } from '../../types/UnitConversion';

describe('SessionCard', () => {
    let commonService: jasmine.SpyObj<Common>;
    let unitConversionService: jasmine.SpyObj<UnitConversion>;

    /**
     * Creates a new `Lap` object with the specified parameters.
     * @param number The lap number.
     * @param time The lap time in milliseconds.
     * @returns A new `Lap` object.
     */
    function makeLap(number: number, time: number): Lap {
        return { lap_number: number, lap_time: time } as Lap;
    }

    /**
     * Creates a new `SessionCard` component instance.
     * @returns A new `SessionCard` component instance.
     */
    function createComponent(): SessionCard {
        const component = new SessionCard(commonService, unitConversionService);
        component.session = {
            id: 'session-a',
            length: 600000,
            average_temperature: 25,
            laps: [makeLap(1, 92000), makeLap(2, 90000)],
        } as Session;

        return component;
    }

    beforeEach(() => {
        commonService = jasmine.createSpyObj<Common>('Common', [
            'formatMsToHoursMinutesAndSeconds',
        ]);
        unitConversionService = jasmine.createSpyObj<UnitConversion>(
            'UnitConversion',
            ['convert'],
        );

        commonService.formatMsToHoursMinutesAndSeconds.and.returnValue('10:00');
        unitConversionService.convert.and.returnValue({
            value: 77,
            unit: '°F',
        });
    });

    it('returns the fastest lap without changing its value', () => {
        const component = createComponent();

        expect(component.getBestLapTime()).toBe(90000);
        expect(component.session.laps[0].lap_number).toBe(2);
    });

    it('formats session length through the common service', () => {
        const component = createComponent();

        expect(component.getSessionLength()).toBe('10:00');
        expect(
            commonService.formatMsToHoursMinutesAndSeconds,
        ).toHaveBeenCalledWith(600000);
    });

    it('converts and formats the average temperature', () => {
        const component = createComponent();

        expect(component.getSessionAverageTemperature()).toBe('77.0 °F');
        expect(unitConversionService.convert).toHaveBeenCalledWith(
            25,
            UnitType.TEMPERATURE,
        );
    });
});
