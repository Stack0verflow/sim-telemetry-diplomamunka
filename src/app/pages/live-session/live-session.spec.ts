import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { LiveSession } from './live-session';
import {
    DEFAULT_USER_SETTINGS,
    SamplingRate,
} from '../../shared/interfaces/User';
import { User } from '../../shared/services/user';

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
