export interface User {
    id: string;
    username: string;
    email: string;
    createdAt: string;
    updatedAt: string;
}

export const UNITS = ['metric', 'imperial'] as const;
export type Unit = (typeof UNITS)[number];

export const LANGUAGES = ['english'] as const;
export type Language = (typeof LANGUAGES)[number];

export const THEMES = ['light', 'dark'] as const;
export type Theme = (typeof THEMES)[number];

export const ACCENT_COLORS = [
    'red',
    'orange',
    'green',
    'blue',
    'purple',
] as const;
export type AccentColor = (typeof ACCENT_COLORS)[number];

export const FONT_SIZE_MIN = 12;
export const FONT_SIZE_MAX = 24;

export interface FontSizeDefinition {
    min: number;
    rem: number;
    vw: number;
    max: number;
    minFloor?: number;
    maxCap?: number;
}

export const FONT_SIZE_DEFINITIONS: Record<string, FontSizeDefinition> = {
    xxl: { min: 46, rem: 1.7, vw: 2.4, max: 56, maxCap: 64 },
    xl: { min: 36, rem: 1.6, vw: 2.2, max: 46, maxCap: 54 },
    h1: { min: 26, rem: 1.5, vw: 2, max: 36 },
    h2: { min: 22, rem: 1.3, vw: 1.5, max: 26 },
    h3: { min: 20, rem: 1.2, vw: 1, max: 23 },
    main: { min: 18, rem: 1, vw: 0.8, max: 20 },
    small: { min: 15, rem: 0.9, vw: 0.5, max: 17 },
    label: { min: 14, rem: 0.8, vw: 0.3, max: 15, minFloor: 8 },
};

export const SAMPLING_RATES = ['low', 'medium', 'high'] as const;
export type SamplingRate = (typeof SAMPLING_RATES)[number];

export const SAMPLING_RATE_DISPLAY_TEXTS = [
    'Low (40 Hz)',
    'Medium (100 Hz)',
    'High (200 Hz)',
] as const;
export type SamplingRateText = (typeof SAMPLING_RATE_DISPLAY_TEXTS)[number];

export const FEEDBACK_DETAILS = ['brief', 'balanced', 'detailed'] as const;
export type FeedbackDetail = (typeof FEEDBACK_DETAILS)[number];

export const COACHING_STYLES = [
    'motivational',
    'balanced',
    'analytical',
] as const;
export type CoachingStyle = (typeof COACHING_STYLES)[number];

export const TRAINING_INTENSITIES = [
    'light',
    'medium',
    'intense',
    'dev',
] as const;
export type TrainingIntensity = (typeof TRAINING_INTENSITIES)[number];

export const SESSION_SYNC_MODES = ['after_session', 'startup_only'] as const;
export type SessionSyncMode = (typeof SESSION_SYNC_MODES)[number];

export const SESSION_SYNC_MODE_DISPLAY_TEXTS = [
    'After each session',
    'On startup only',
] as const;
export type SessionSyncModeText =
    (typeof SESSION_SYNC_MODE_DISPLAY_TEXTS)[number];

export const SESSION_VISIBILITIES = ['private', 'public'] as const;
export type SessionVisibility = (typeof SESSION_VISIBILITIES)[number];

export const SETUP_VISIBILITIES = ['private', 'public'] as const;
export type SetupVisibility = (typeof SETUP_VISIBILITIES)[number];

export interface UserSettings {
    launch_on_system_startup: boolean;
    launch_in_background_on_system_startup: boolean;
    minimize_to_system_tray: boolean;
    enable_sound_effects: boolean;
    unit: Unit;
    language: Language;
    theme: Theme;
    accent_color: AccentColor;
    font_size: number;
    show_animations: boolean;
    show_confidence_on_analysis: boolean;
    auto_detect_games: boolean;
    default_udp_port: number;
    default_sampling_rate: SamplingRate;
    session_auto_start: boolean;
    feedback_detail_level: FeedbackDetail;
    coaching_style: CoachingStyle;
    training_plan_intensity: TrainingIntensity;
    enable_hardware_acceleration: boolean;
    auto_sync_sessions: boolean;
    session_sync_mode: SessionSyncMode;
    synced_session_visibility: SessionVisibility;
    auto_sync_setups: boolean;
    synced_setup_visibility: SetupVisibility;
}

export const DEFAULT_USER_SETTINGS: UserSettings = {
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
    enable_hardware_acceleration: true,
    auto_sync_sessions: false,
    session_sync_mode: 'after_session',
    synced_session_visibility: 'private',
    auto_sync_setups: false,
    synced_setup_visibility: 'private',
};
