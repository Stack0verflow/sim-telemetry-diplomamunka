import { ComponentFixture, TestBed } from '@angular/core/testing';

import { SessionCard } from './session-card';
import { provideRouter } from '@angular/router';
import { Session } from '../../interfaces/Session';
import { Common } from '../../services/common';
import { UnitConversion } from '../../services/unit-conversion';

describe('SessionCard', () => {
    let component: SessionCard;
    let fixture: ComponentFixture<SessionCard>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [SessionCard],
            providers: [
                provideRouter([]),
                {
                    provide: Common,
                    useValue: {
                        formatMsToHoursMinutesAndSeconds: () => '10:00',
                    },
                },
                {
                    provide: UnitConversion,
                    useValue: {
                        convert: () => ({ value: 25, unit: '°C' }),
                    },
                },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(SessionCard);

        const session: Session = {
            id: 'session-a',
            user_id: null,
            game_id: 'game-a',
            layout_id: 'layout-a',
            car_id: 'car-a',
            status: 'completed',
            length: 600_000,
            session_type: 'practice',
            is_online: false,
            started_at: '2026-08-14T10:00:00Z',
            ended_at: '2026-08-14T10:10:00Z',
            conditions: 'dry',
            average_temperature: 25,
            analysis_status: 'completed',
            analysis_generated_at: null,
            reference_lap_id: null,
            analysis_metrics: [],
            analysis_feedback: [],
            laps: [],
        };

        fixture.componentRef.setInput('session', session);
        fixture.componentRef.setInput('gameName', 'Game A');
        fixture.componentRef.setInput('trackName', 'Track A');
        fixture.componentRef.setInput('carName', 'Car A');

        // Avoid getBestLapTime() accessing laps[0]
        fixture.componentRef.setInput('showBestLap', false);

        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
