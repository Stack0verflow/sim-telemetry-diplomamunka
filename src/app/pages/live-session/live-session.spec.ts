import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { LiveSession } from './live-session';
import {
    DEFAULT_USER_SETTINGS,
    SamplingRate,
} from '../../shared/interfaces/User';
import { User } from '../../shared/services/user';
import { Telemetry } from '../../shared/interfaces/Telemetry';

describe('LiveSession', () => {
    let component: LiveSession;
    let fixture: ComponentFixture<LiveSession>;
    let userService: User;
    // IPC calls made during the test, used to verify that the correct commands were sent to the backend
    let ipcCalls: Array<{ command: string; payload?: Record<string, unknown> }>;

    beforeEach(async () => {
        ipcCalls = [];
        mockIPC(
            (command, payload) => {
                ipcCalls.push({
                    command,
                    payload: payload as Record<string, unknown> | undefined,
                });

                if (
                    command === 'get_all_tracks' ||
                    command === 'get_all_track_layouts'
                ) {
                    return [];
                }

                return undefined;
            },
            { shouldMockEvents: true },
        );

        await TestBed.configureTestingModule({
            imports: [LiveSession],
        }).compileComponents();

        fixture = TestBed.createComponent(LiveSession);
        component = fixture.componentInstance;
        userService = TestBed.inject(User);
        fixture.detectChanges();
    });

    afterEach(() => {
        localStorage.removeItem(userService.userSettingsKey);
        clearMocks();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });

    it('uses safe display fallbacks for unavailable optional telemetry', () => {
        component.currentTelemetry = {
            physics: {
                speed: 100,
                throttle: 0.5,
                brake: 0.25,
                steering_angle: 0,
                brake_bias: null,
                tyre_temps: null,
                is_engine_running: null,
            },
            session: {
                game_status: 'Live',
                session_type: 'Practice',
                current_lap_time: 1000,
                last_lap_time: 90000,
                completed_laps: 0,
                is_valid_lap: true,
                normalized_track_position: 0.5,
            },
            static_info: {
                game_name: 'Test',
                car_model: 'car',
                track_name: 'track',
                max_rpm: null,
                max_fuel: null,
                is_online: false,
            },
            timestamp: 1,
        } as Telemetry;

        expect(component.getBrakeBiasValue()).toBe(0);
        expect(component.getTyres().map((tyre) => tyre.temp)).toEqual([
            0, 0, 0, 0,
        ]);
        expect(component.getMaxRpmValue()).toBe(0);
        expect(component.getSpeedText()).toContain('100');
    });

    (['low', 'medium', 'high'] as SamplingRate[]).forEach((samplingRate) => {
        it(`should start a session with the saved ${samplingRate} sampling rate`, async () => {
            userService.saveSettings({
                ...DEFAULT_USER_SETTINGS,
                default_sampling_rate: samplingRate,
            });

            await component.startSession();

            const startSessionCall = ipcCalls.find(
                ({ command }) => command === 'start_session',
            );
            expect(startSessionCall?.payload).toEqual({ samplingRate });
        });
    });
});
