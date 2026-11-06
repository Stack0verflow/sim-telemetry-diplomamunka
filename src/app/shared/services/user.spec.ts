import { TestBed } from '@angular/core/testing';

import { User } from './user';
import { UserSettings } from '../interfaces/User';
import { environment } from '../../../environments/environment';

describe('User', () => {
    let service: User;
    const storageKey = 'userSettings';
    const guestUsernameKey = 'guestUsername';
    const fontTokens = [
        'xxl',
        'xl',
        'h1',
        'h2',
        'h3',
        'main',
        'small',
        'label',
    ];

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
        enable_hardware_acceleration: false,
        auto_detect_games: false,
        default_udp_port: 12345,
        default_sampling_rate: 'high',
        session_auto_start: false,
        feedback_detail_level: 'brief',
        coaching_style: 'analytical',
        training_plan_intensity: 'intense',
        auto_sync_sessions: true,
        session_sync_mode: 'startup_only',
        synced_session_visibility: 'public',
        auto_sync_setups: true,
        synced_setup_visibility: 'private',
    };

    beforeEach(() => {
        TestBed.configureTestingModule({});
        service = TestBed.inject(User);
        localStorage.removeItem(storageKey);
        localStorage.removeItem(guestUsernameKey);
    });

    // clean up persisted settings and root appearance attributes after each test
    afterEach(() => {
        localStorage.removeItem(storageKey);
        localStorage.removeItem(guestUsernameKey);
        delete document.documentElement.dataset['theme'];
        delete document.documentElement.dataset['accentColor'];
        document.documentElement.classList.remove('animations-disabled');
        document.documentElement.style.removeProperty('color-scheme');
        fontTokens.forEach((token) =>
            document.documentElement.style.removeProperty(`--font-${token}`),
        );
    });

    it('should load valid settings from local storage', () => {
        localStorage.setItem(storageKey, JSON.stringify(validSettings));

        expect(service.getSettings()).toEqual(validSettings);
        expect(document.documentElement.dataset['theme']).toBe('dark');
        expect(document.documentElement.dataset['accentColor']).toBe('purple');
        expect(document.documentElement.style.colorScheme).toBe('dark');
    });

    it('enables hardware acceleration when upgrading older stored settings', () => {
        const { enable_hardware_acceleration: _, ...olderSettings } =
            validSettings;
        localStorage.setItem(storageKey, JSON.stringify(olderSettings));

        expect(service.getSettings().enable_hardware_acceleration).toBeTrue();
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
            enable_hardware_acceleration: true,
            auto_detect_games: true,
            default_udp_port: 20777,
            default_sampling_rate: 'medium',
            session_auto_start: false,
            feedback_detail_level: 'balanced',
            coaching_style: 'balanced',
            training_plan_intensity: 'medium',
            auto_sync_sessions: false,
            session_sync_mode: 'after_session',
            synced_session_visibility: 'private',
            auto_sync_setups: false,
            synced_setup_visibility: 'private',
        });
        expect(JSON.parse(localStorage.getItem(storageKey) ?? '')).toEqual(
            settings,
        );
        expect(document.documentElement.dataset['accentColor']).toBe('red');
        expect(
            document.documentElement.style.getPropertyValue('--font-xxl'),
        ).toBe('clamp(46px, calc(1.7rem + 2.4vw), 56px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-xl'),
        ).toBe('clamp(36px, calc(1.6rem + 2.2vw), 46px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-h1'),
        ).toBe('clamp(26px, calc(1.5rem + 2vw), 36px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-h2'),
        ).toBe('clamp(22px, calc(1.3rem + 1.5vw), 26px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-h3'),
        ).toBe('clamp(20px, calc(1.2rem + 1vw), 23px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-main'),
        ).toBe('clamp(18px, calc(1rem + 0.8vw), 20px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-small'),
        ).toBe('clamp(15px, calc(0.9rem + 0.5vw), 17px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-label'),
        ).toBe('clamp(14px, calc(0.8rem + 0.3vw), 15px)');
    });

    it('should proportionally scale font tokens at the minimum setting', () => {
        service.saveSettings({ ...validSettings, font_size: 12 });

        expect(
            document.documentElement.style.getPropertyValue('--font-main'),
        ).toBe('clamp(12px, calc(0.6667rem + 0.5333vw), 14px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-label'),
        ).toBe('clamp(9.3333px, calc(0.5333rem + 0.2vw), 10.5px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-xl'),
        ).toBe('clamp(24px, calc(1.0667rem + 1.4667vw), 32.2px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-xxl'),
        ).toBe('clamp(30.6667px, calc(1.1333rem + 1.6vw), 39.2px)');
    });

    it('should cap large font tokens at the maximum setting', () => {
        service.saveSettings({ ...validSettings, font_size: 24 });

        expect(
            document.documentElement.style.getPropertyValue('--font-main'),
        ).toBe('clamp(24px, calc(1.3333rem + 1.0667vw), 26px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-label'),
        ).toBe('clamp(18.6667px, calc(1.0667rem + 0.4vw), 19.5px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-xl'),
        ).toBe('clamp(48px, calc(2.1333rem + 2.9333vw), 54px)');
        expect(
            document.documentElement.style.getPropertyValue('--font-xxl'),
        ).toBe('clamp(61.3333px, calc(2.2667rem + 3.2vw), 64px)');
    });

    it('should enforce the label font floor', () => {
        service.applyFontSizePreference(8);

        expect(
            document.documentElement.style.getPropertyValue('--font-label'),
        ).toBe('clamp(8px, calc(0.3556rem + 0.1333vw), 8px)');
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
                enable_hardware_acceleration: 'false',
                default_sampling_rate: 'unsupported',
                session_sync_mode: 'unsupported',
                synced_session_visibility: 'unsupported',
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
        expect(settings.enable_hardware_acceleration).toBeTrue();
        expect(settings.default_udp_port).toBe(20777);
        expect(settings.default_sampling_rate).toBe('medium');
        expect(settings.auto_sync_sessions).toBeFalse();
        expect(settings.session_sync_mode).toBe('after_session');
        expect(settings.synced_session_visibility).toBe('private');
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

    it('stores and retrieves the guest username', () => {
        expect(service.getGuestUsername()).toBe('');

        service.saveGuestUsername('Test Driver');

        expect(service.getGuestUsername()).toBe('Test Driver');
    });

    it('tracks the unit preference after settings are saved', () => {
        expect(service.getUnitPreference()).toBe('metric');

        service.saveSettings(validSettings);

        expect(service.getUnitPreference()).toBe('imperial');
    });

    it('toggles the animations-disabled root class', () => {
        service.applyAnimationPreference(false);
        expect(
            document.documentElement.classList.contains('animations-disabled'),
        ).toBeTrue();

        service.applyAnimationPreference(true);
        expect(
            document.documentElement.classList.contains('animations-disabled'),
        ).toBeFalse();
    });

    it('excludes developer training intensity outside developer mode', () => {
        const originalDeveloperTools = environment.developerTools;
        environment.developerTools = false;

        try {
            expect(service.getAllowedTrainingIntensities()).toEqual([
                'light',
                'medium',
                'intense',
            ]);
        } finally {
            environment.developerTools = originalDeveloperTools;
        }

        expect(service.getAllowedTrainingIntensities()).toContain('dev');
    });

    it('recognizes records but rejects arrays and null', () => {
        expect(service.isRecord({ setting: true })).toBeTrue();
        expect(service.isRecord([])).toBeFalse();
        expect(service.isRecord(null)).toBeFalse();
        expect(service.isRecord('settings')).toBeFalse();
    });

    it('uses valid primitive values and rejects invalid ones', () => {
        expect(service.booleanOrDefault(false, true)).toBeFalse();
        expect(service.booleanOrDefault('false', true)).toBeTrue();

        expect(service.numberOrDefault(0, 10)).toBe(0);
        expect(service.numberOrDefault(Number.POSITIVE_INFINITY, 10)).toBe(10);
        expect(service.numberOrDefault('10', 5)).toBe(5);

        expect(service.numberInRangeOrDefault(18, 12, 12, 24)).toBe(18);
        expect(service.numberInRangeOrDefault(18.5, 12, 12, 24)).toBe(12);
        expect(service.numberInRangeOrDefault(25, 12, 12, 24)).toBe(12);
        expect(service.numberInRangeOrDefault('18', 12, 12, 24)).toBe(12);

        expect(
            service.fixedValueOrDefault('dark', ['light', 'dark'], 'light'),
        ).toBe('dark');
        expect(
            service.fixedValueOrDefault('blue', ['light', 'dark'], 'light'),
        ).toBe('light');
        expect(service.fixedValueOrDefault(1, ['light', 'dark'], 'light')).toBe(
            'light',
        );
    });

    it('normalizes non-object settings to defaults', () => {
        expect(service.normalizeSettings(null)).toEqual(
            jasmine.objectContaining({
                unit: 'metric',
                theme: 'dark',
                font_size: 18,
            }),
        );
        expect(service.normalizeSettings([])).toEqual(
            jasmine.objectContaining({
                unit: 'metric',
                theme: 'dark',
                font_size: 18,
            }),
        );
    });

    it('formats font-size values without unnecessary trailing zeros', () => {
        expect(service.formatFontSize(12)).toBe('12');
        expect(service.formatFontSize(1.234567)).toBe('1.2346');
    });
});
