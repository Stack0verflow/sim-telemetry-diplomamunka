import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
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
        TestBed.configureTestingModule({
            imports: [SessionCard],
            providers: [
                provideRouter([]),
                { provide: Common, useValue: commonService },
                {
                    provide: UnitConversion,
                    useValue: unitConversionService,
                },
            ],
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

    it('keeps cloud controls opt-in', () => {
        const component = createComponent();

        expect(component.showCloudControls).toBeFalse();
    });

    it('renders cloud controls only when explicitly enabled', () => {
        const fixture = TestBed.createComponent(SessionCard);
        const component = fixture.componentInstance;
        component.session = {
            ...createComponent().session,
            started_at: '2026-10-18T10:00:00Z',
            conditions: 'dry',
            session_type: 'practice',
            is_synced: false,
        } as Session;
        component.gameName = 'Game';
        component.trackName = 'Track';
        component.carName = 'Car';

        fixture.detectChanges();
        expect(
            fixture.nativeElement.querySelector('.cloud-actions'),
        ).toBeNull();

        component.showCloudControls = true;
        fixture.detectChanges();
        expect(
            fixture.nativeElement.querySelector('.synchronize-button'),
        ).not.toBeNull();
    });

    it('emits upload, removal and inverse visibility requests', () => {
        const component = createComponent();
        component.session.is_synced = true;
        component.session.server_is_public = false;
        const synchronize = spyOn(component.synchronizeRequested, 'emit');
        const remove = spyOn(component.removeRemoteRequested, 'emit');
        const visibility = spyOn(component.visibilityChangeRequested, 'emit');

        component.requestSynchronization();
        component.requestRemoteRemoval();
        component.requestVisibilityChange();

        expect(synchronize).toHaveBeenCalledOnceWith(component.session);
        expect(remove).toHaveBeenCalledOnceWith(component.session);
        expect(visibility).toHaveBeenCalledOnceWith({
            session: component.session,
            isPublic: true,
        });
    });

    it('does not emit cloud requests while an action is pending', () => {
        const component = createComponent();
        component.cloudActionPending = true;
        const synchronize = spyOn(component.synchronizeRequested, 'emit');
        const remove = spyOn(component.removeRemoteRequested, 'emit');
        const visibility = spyOn(component.visibilityChangeRequested, 'emit');

        component.requestSynchronization();
        component.requestRemoteRemoval();
        component.requestVisibilityChange();

        expect(synchronize).not.toHaveBeenCalled();
        expect(remove).not.toHaveBeenCalled();
        expect(visibility).not.toHaveBeenCalled();
    });
});
