import { Injectable } from '@angular/core';
import {
    AccentColor,
    ACCENT_COLORS,
    COACHING_STYLES,
    DEFAULT_USER_SETTINGS,
    FEEDBACK_DETAILS,
    FONT_SIZE_MIN,
    FONT_SIZE_MAX,
    FONT_SIZE_DEFINITIONS,
    LANGUAGES,
    SAMPLING_RATES,
    SESSION_SYNC_MODES,
    SESSION_VISIBILITIES,
    SETUP_VISIBILITIES,
    Theme,
    THEMES,
    TRAINING_INTENSITIES,
    Unit,
    UNITS,
    UserSettings,
} from '../interfaces/User';
import { environment } from '../../../environments/environment';

@Injectable({
    providedIn: 'root',
})
export class User {
    userSettingsKey = 'userSettings';
    guestUsernameKey = 'guestUsername';
    unitPreference: Unit = DEFAULT_USER_SETTINGS.unit;

    getSettings(): UserSettings {
        const storedSettings = localStorage.getItem(this.userSettingsKey);

        // if there are no stored settings, return the default settings and save them to localStorage
        if (storedSettings === null) {
            // copy the default settings to avoid mutating the original object
            const defaultSettings = { ...DEFAULT_USER_SETTINGS };
            this.saveSettings(defaultSettings);
            return defaultSettings;
        }

        // if there are stored settings, parse them and return them
        try {
            const settings = this.normalizeSettings(JSON.parse(storedSettings));
            this.saveSettings(settings);
            return settings;
        } catch {
            // copy the default settings to avoid mutating the original object
            const defaultSettings = { ...DEFAULT_USER_SETTINGS };
            this.saveSettings(defaultSettings);
            return defaultSettings;
        }
    }

    saveSettings(settings: UserSettings): void {
        localStorage.setItem(this.userSettingsKey, JSON.stringify(settings));
        this.unitPreference = settings.unit;
        this.applyAnimationPreference(settings.show_animations);
        this.applyThemePreference(settings.theme);
        this.applyAccentColorPreference(settings.accent_color);
        this.applyFontSizePreference(settings.font_size);
    }

    // applies the user's animation preference by adding or removing a CSS class on the document's root element
    applyAnimationPreference(showAnimations: boolean): void {
        document.documentElement.classList.toggle(
            'animations-disabled',
            !showAnimations,
        );
    }

    // applies the user's theme preference to the document root
    applyThemePreference(theme: Theme): void {
        document.documentElement.dataset['theme'] = theme;
        document.documentElement.style.colorScheme = theme;
    }

    // applies the user's accent color preference to the document root
    applyAccentColorPreference(accentColor: AccentColor): void {
        document.documentElement.dataset['accentColor'] = accentColor;
    }

    // scales the application typography tokens relative to the default setting
    applyFontSizePreference(fontSize: number): void {
        const defaultFontSize = DEFAULT_USER_SETTINGS.font_size;
        const defaultFontSizeMax = defaultFontSize + 2;
        const scale = fontSize / defaultFontSize;

        Object.entries(FONT_SIZE_DEFINITIONS).forEach(([name, definition]) => {
            const min = Math.max(
                definition.minFloor ?? 0,
                fontSize * (definition.min / defaultFontSize),
            );

            const scaledMax = Math.min(
                definition.maxCap ?? Number.POSITIVE_INFINITY,
                (fontSize + 2) * (definition.max / defaultFontSizeMax),
            );

            const max = Math.max(min, scaledMax);
            const rem = definition.rem * scale;
            const vw = definition.vw * scale;
            const clamp = `clamp(${this.formatFontSize(min)}px, calc(${this.formatFontSize(rem)}rem + ${this.formatFontSize(vw)}vw), ${this.formatFontSize(max)}px)`;

            document.documentElement.style.setProperty(`--font-${name}`, clamp);
        });
    }

    // limits generated values to four decimal places while keeping whole values readable
    formatFontSize(value: number): string {
        return Number(value.toFixed(4)).toString();
    }

    getUnitPreference(): Unit {
        return this.unitPreference;
    }

    getGuestUsername(): string {
        return localStorage.getItem(this.guestUsernameKey) ?? '';
    }

    saveGuestUsername(username: string): void {
        localStorage.setItem(this.guestUsernameKey, username);
    }

    getAllowedTrainingIntensities(): (typeof TRAINING_INTENSITIES)[number][] {
        return environment.developerTools
            ? [...TRAINING_INTENSITIES]
            : TRAINING_INTENSITIES.filter((intensity) => intensity !== 'dev');
    }

    // normalizes the settings object by ensuring that all properties are present and have valid values
    normalizeSettings(value: unknown): UserSettings {
        const settings = this.isRecord(value) ? value : {};
        const allowedTrainingIntensities = this.getAllowedTrainingIntensities();

        return {
            launch_on_system_startup: this.booleanOrDefault(
                settings['launch_on_system_startup'],
                DEFAULT_USER_SETTINGS.launch_on_system_startup,
            ),
            launch_in_background_on_system_startup: this.booleanOrDefault(
                settings['launch_in_background_on_system_startup'],
                DEFAULT_USER_SETTINGS.launch_in_background_on_system_startup,
            ),
            minimize_to_system_tray: this.booleanOrDefault(
                settings['minimize_to_system_tray'],
                DEFAULT_USER_SETTINGS.minimize_to_system_tray,
            ),
            enable_sound_effects: this.booleanOrDefault(
                settings['enable_sound_effects'],
                DEFAULT_USER_SETTINGS.enable_sound_effects,
            ),
            unit: this.fixedValueOrDefault(
                settings['unit'],
                UNITS,
                DEFAULT_USER_SETTINGS.unit,
            ),
            language: this.fixedValueOrDefault(
                settings['language'],
                LANGUAGES,
                DEFAULT_USER_SETTINGS.language,
            ),
            theme: this.fixedValueOrDefault(
                settings['theme'],
                THEMES,
                DEFAULT_USER_SETTINGS.theme,
            ),
            accent_color: this.fixedValueOrDefault(
                settings['accent_color'],
                ACCENT_COLORS,
                DEFAULT_USER_SETTINGS.accent_color,
            ),
            font_size: this.numberInRangeOrDefault(
                settings['font_size'],
                DEFAULT_USER_SETTINGS.font_size,
                FONT_SIZE_MIN,
                FONT_SIZE_MAX,
            ),
            show_animations: this.booleanOrDefault(
                settings['show_animations'],
                DEFAULT_USER_SETTINGS.show_animations,
            ),
            show_confidence_on_analysis: this.booleanOrDefault(
                settings['show_confidence_on_analysis'],
                DEFAULT_USER_SETTINGS.show_confidence_on_analysis,
            ),
            enable_hardware_acceleration: this.booleanOrDefault(
                settings['enable_hardware_acceleration'],
                DEFAULT_USER_SETTINGS.enable_hardware_acceleration,
            ),
            auto_detect_games: this.booleanOrDefault(
                settings['auto_detect_games'],
                DEFAULT_USER_SETTINGS.auto_detect_games,
            ),
            default_udp_port: this.numberOrDefault(
                settings['default_udp_port'],
                DEFAULT_USER_SETTINGS.default_udp_port,
            ),
            default_sampling_rate: this.fixedValueOrDefault(
                settings['default_sampling_rate'],
                SAMPLING_RATES,
                DEFAULT_USER_SETTINGS.default_sampling_rate,
            ),
            session_auto_start: this.booleanOrDefault(
                settings['session_auto_start'],
                DEFAULT_USER_SETTINGS.session_auto_start,
            ),
            feedback_detail_level: this.fixedValueOrDefault(
                settings['feedback_detail_level'],
                FEEDBACK_DETAILS,
                DEFAULT_USER_SETTINGS.feedback_detail_level,
            ),
            coaching_style: this.fixedValueOrDefault(
                settings['coaching_style'],
                COACHING_STYLES,
                DEFAULT_USER_SETTINGS.coaching_style,
            ),
            training_plan_intensity: this.fixedValueOrDefault(
                settings['training_plan_intensity'],
                allowedTrainingIntensities,
                DEFAULT_USER_SETTINGS.training_plan_intensity,
            ),
            auto_sync_sessions: this.booleanOrDefault(
                settings['auto_sync_sessions'],
                DEFAULT_USER_SETTINGS.auto_sync_sessions,
            ),
            session_sync_mode: this.fixedValueOrDefault(
                settings['session_sync_mode'],
                SESSION_SYNC_MODES,
                DEFAULT_USER_SETTINGS.session_sync_mode,
            ),
            synced_session_visibility: this.fixedValueOrDefault(
                settings['synced_session_visibility'],
                SESSION_VISIBILITIES,
                DEFAULT_USER_SETTINGS.synced_session_visibility,
            ),
            auto_sync_setups: this.booleanOrDefault(
                settings['auto_sync_setups'],
                DEFAULT_USER_SETTINGS.auto_sync_setups,
            ),
            synced_setup_visibility: this.fixedValueOrDefault(
                settings['synced_setup_visibility'],
                SETUP_VISIBILITIES,
                DEFAULT_USER_SETTINGS.synced_setup_visibility,
            ),
        };
    }

    // checks if a value is a record (object with string keys)
    isRecord(value: unknown): value is Record<string, unknown> {
        return (
            typeof value === 'object' && value !== null && !Array.isArray(value)
        );
    }

    // returns the value if it is a boolean or the default value
    booleanOrDefault(value: unknown, defaultValue: boolean): boolean {
        return typeof value === 'boolean' ? value : defaultValue;
    }

    // returns the value if it is a number or the default value
    numberOrDefault(value: unknown, defaultValue: number): number {
        return typeof value === 'number' && Number.isFinite(value)
            ? value
            : defaultValue;
    }

    // returns an integer within the given range or the default value
    numberInRangeOrDefault(
        value: unknown,
        defaultValue: number,
        min: number,
        max: number,
    ): number {
        return typeof value === 'number' &&
            Number.isInteger(value) &&
            value >= min &&
            value <= max
            ? value
            : defaultValue;
    }

    // returns the value if it is a string and is in the allowed values or the default value
    fixedValueOrDefault<T extends string>(
        value: unknown,
        allowedValues: readonly T[],
        defaultValue: T,
    ): T {
        return typeof value === 'string' && allowedValues.includes(value as T)
            ? (value as T)
            : defaultValue;
    }
}
