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

export const SAMPLING_RATES = ['low', 'medium', 'high'] as const;
export type SamplingRate = (typeof SAMPLING_RATES)[number];

export const COACHING_STYLES = [
    'motivational',
    'balanced',
    'analytical',
] as const;
export type CoachingStyle = (typeof COACHING_STYLES)[number];

export const FEEDBACK_DETAILS = ['detailed', 'balanced', 'brief'] as const;
export type FeedbackDetail = (typeof FEEDBACK_DETAILS)[number];

export const TRAINING_INTENSITIES = ['light', 'medium', 'intense'] as const;
export type TrainingIntensity = (typeof TRAINING_INTENSITIES)[number];

export const SYNC_INTERVALS = ['immediately', 'hourly', 'daily'] as const;
export type SyncInterval = (typeof SYNC_INTERVALS)[number];

export interface UserSettings {
    launch_on_system_startup: boolean;
    launch_in_background_on_system_startup: boolean;
    minimize_to_system_tray: boolean;
    unit: Unit;
    language: Language;
    theme: Theme;
    accent_color: AccentColor;
    font_size: number;
    show_animations: boolean;
    auto_detect_games: boolean;
    default_udp_port: number;
    default_sampling_rate: SamplingRate;
    session_auto_start: boolean;
    coaching_style: CoachingStyle;
    feedback_detail_level: FeedbackDetail;
    training_plan_intensity: TrainingIntensity;
    auto_sync_telemetry_data: boolean;
    sync_interval: SyncInterval;
}

export const DEFAULT_USER_SETTINGS: UserSettings = {
    launch_on_system_startup: true,
    launch_in_background_on_system_startup: true,
    minimize_to_system_tray: true,
    unit: 'metric',
    language: 'english',
    theme: 'dark',
    accent_color: 'red',
    font_size: 18,
    show_animations: true,
    auto_detect_games: true,
    default_udp_port: 20777,
    default_sampling_rate: 'medium',
    session_auto_start: false,
    coaching_style: 'balanced',
    feedback_detail_level: 'balanced',
    training_plan_intensity: 'medium',
    auto_sync_telemetry_data: true,
    sync_interval: 'immediately',
};
