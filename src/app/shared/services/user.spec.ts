import { TestBed } from '@angular/core/testing';

import { User } from './user';
import { UserSettings } from '../interfaces/User';

describe('User', () => {
    let service: User;
    const storageKey = 'userSettings';

    const validSettings: UserSettings = {
        launch_on_system_startup: false,
        launch_in_background_on_system_startup: false,
        minimize_to_system_tray: false,
        enable_sound_effects: true,
        unit: 'imperial',
        language: 'english',
        theme: 'dark',
        accent_color: 'purple',
        font_size: 20,
        show_animations: false,
        show_confidence_on_analysis: false,
        auto_detect_games: false,
        default_udp_port: 12345,
        default_sampling_rate: 'high',
        session_auto_start: false,
        feedback_detail_level: 'brief',
        coaching_style: 'analytical',
        training_plan_intensity: 'intense',
        auto_sync_telemetry_data: false,
        sync_interval: 'immediately',
    };

    beforeEach(() => {
        TestBed.configureTestingModule({});
        service = TestBed.inject(User);
        localStorage.removeItem(storageKey);
    });

    // clean up persisted settings and root appearance attributes after each test
    afterEach(() => {
        localStorage.removeItem(storageKey);
        delete document.documentElement.dataset['theme'];
        delete document.documentElement.dataset['accentColor'];
        document.documentElement.style.removeProperty('color-scheme');
    });

    it('should be created', () => {
        expect(service).toBeTruthy();
    });

    it('should load valid settings from local storage', () => {
        localStorage.setItem(storageKey, JSON.stringify(validSettings));

        expect(service.getSettings()).toEqual(validSettings);
        expect(document.documentElement.dataset['theme']).toBe('dark');
        expect(document.documentElement.dataset['accentColor']).toBe('purple');
        expect(document.documentElement.style.colorScheme).toBe('dark');
    });

    it('should apply a persisted light theme when loading settings', () => {
        localStorage.setItem(
            storageKey,
            JSON.stringify({ ...validSettings, theme: 'light' }),
        );

        expect(service.getSettings().theme).toBe('light');
        expect(document.documentElement.dataset['theme']).toBe('light');
        expect(document.documentElement.style.colorScheme).toBe('light');
    });

    it('should create and persist default settings when none are stored', () => {
        const settings = service.getSettings();

        expect(settings).toEqual({
            launch_on_system_startup: false,
            launch_in_background_on_system_startup: false,
            minimize_to_system_tray: true,
            enable_sound_effects: true,
            unit: 'metric',
            language: 'english',
            theme: 'dark',
            accent_color: 'red',
            font_size: 18,
            show_animations: true,
            show_confidence_on_analysis: true,
            auto_detect_games: true,
            default_udp_port: 20777,
            default_sampling_rate: 'medium',
            session_auto_start: false,
            feedback_detail_level: 'balanced',
            coaching_style: 'balanced',
            training_plan_intensity: 'medium',
            auto_sync_telemetry_data: true,
            sync_interval: 'immediately',
        });
        expect(JSON.parse(localStorage.getItem(storageKey) ?? '')).toEqual(
            settings,
        );
        expect(document.documentElement.dataset['accentColor']).toBe('red');
    });

    it('should repair malformed, incomplete, and invalid settings', () => {
        localStorage.setItem(
            storageKey,
            JSON.stringify({
                unit: 'unsupported',
                theme: 'unsupported',
                accent_color: 'unsupported',
                font_size: 25,
                show_animations: false,
                default_sampling_rate: 'unsupported',
            }),
        );

        const settings = service.getSettings();

        expect(settings.unit).toBe('metric');
        expect(settings.theme).toBe('dark');
        expect(settings.accent_color).toBe('red');
        expect(document.documentElement.dataset['theme']).toBe('dark');
        expect(document.documentElement.dataset['accentColor']).toBe('red');
        expect(document.documentElement.style.colorScheme).toBe('dark');
        expect(settings.font_size).toBe(18);
        expect(settings.show_animations).toBeFalse();
        expect(settings.default_udp_port).toBe(20777);
        expect(settings.default_sampling_rate).toBe('medium');
        expect(JSON.parse(localStorage.getItem(storageKey) ?? '')).toEqual(
            settings,
        );

        localStorage.setItem(storageKey, '{invalid json');
        expect(service.getSettings().unit).toBe('metric');
        expect(document.documentElement.dataset['accentColor']).toBe('red');
    });

    it('should reject non-integer font sizes', () => {
        localStorage.setItem(
            storageKey,
            JSON.stringify({ ...validSettings, font_size: 18.5 }),
        );

        expect(service.getSettings().font_size).toBe(18);
    });

    it('should save a complete settings object', () => {
        const lightSettings = { ...validSettings, theme: 'light' as const };

        service.saveSettings(lightSettings);

        expect(JSON.parse(localStorage.getItem(storageKey) ?? '')).toEqual(
            lightSettings,
        );
        expect(document.documentElement.dataset['theme']).toBe('light');
        expect(document.documentElement.dataset['accentColor']).toBe('purple');
        expect(document.documentElement.style.colorScheme).toBe('light');
    });

    it('should apply and persist every supported accent color', () => {
        const accentColors = [
            'red',
            'orange',
            'green',
            'blue',
            'purple',
        ] as const;

        accentColors.forEach((accentColor) => {
            service.saveSettings({
                ...validSettings,
                accent_color: accentColor,
            });

            expect(document.documentElement.dataset['accentColor']).toBe(
                accentColor,
            );
            expect(
                JSON.parse(localStorage.getItem(storageKey) ?? '')[
                    'accent_color'
                ],
            ).toBe(accentColor);
        });
    });
});
