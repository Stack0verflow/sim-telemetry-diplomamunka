import '@wdio/tauri-service';
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const repositoryRoot = process.cwd();
const isWindows = process.platform === 'win32';
const cargoTargetDirectory =
    process.env['CARGO_TARGET_DIR'] ??
    (isWindows
        ? path.join(path.parse(repositoryRoot).root, 'sim-tgt')
        : path.join(repositoryRoot, 'src-tauri', 'target'));
const appBinaryPath = path.join(
    cargoTargetDirectory,
    'debug',
    isWindows ? 'sim-telemetry.exe' : 'sim-telemetry',
);
const artifactDirectory = path.join(repositoryRoot, 'e2e-artifacts');
const restartedAppPidPath = path.join(artifactDirectory, 'restarted-app.pid');

/** Represents the manifest returned by the E2E fixture reset command. */
export interface E2eFixtureManifest {
    primarySessionId: string;
    comparisonSessionId: string;
    primarySetupId: string;
    comparisonSetupId: string;
    trainingPlanId: string;
}

/** Represents the default user settings for E2E tests. */
const settings = {
    launch_on_system_startup: false,
    launch_in_background_on_system_startup: false,
    minimize_to_system_tray: false,
    enable_sound_effects: false,
    unit: 'metric',
    language: 'english',
    theme: 'dark',
    accent_color: 'red',
    font_size: 18,
    show_animations: false,
    show_confidence_on_analysis: true,
    auto_detect_games: false,
    default_udp_port: 20777,
    default_sampling_rate: 'medium',
    session_auto_start: false,
    feedback_detail_level: 'balanced',
    coaching_style: 'balanced',
    training_plan_intensity: 'medium',
    enable_hardware_acceleration: false,
    auto_sync_sessions: false,
    session_sync_mode: 'after_session',
    synced_session_visibility: 'private',
    auto_sync_setups: false,
    synced_setup_visibility: 'private',
};

/**
 * Scenario types for deterministic training-plan states in E2E tests.
 *
 * # Variants
 * - `empty`: No workouts have been completed.
 * - `pending`: Some workouts are pending completion.
 * - `nearly_complete`: Most workouts are completed, with only a few remaining.
 */
export type TrainingScenario = 'empty' | 'pending' | 'nearly_complete';

export interface E2eTrainingScenarioManifest {
    planStatus: string;
    completedWorkouts: number;
}

/** Waits until the Angular application has completed startup. */
export async function waitForAppReady(): Promise<void> {
    await $('body').waitForExist({ timeout: 30000 });
    await $('#startup-loading').waitForExist({
        reverse: true,
        timeout: 30000,
    });
    await $('main h1').waitForDisplayed({ timeout: 15000 });
}

/**
 * Resets the application to a clean state for E2E tests and returns the fixture manifest.
 */
export async function resetApp(): Promise<E2eFixtureManifest> {
    await waitForAppReady();
    const manifest = (await browser.tauri.execute(async ({ core }) =>
        core.invoke('e2e_reset_fixture'),
    )) as E2eFixtureManifest;

    await browser.execute((e2eSettings) => {
        localStorage.clear();
        localStorage.setItem('userSettings', JSON.stringify(e2eSettings));
        localStorage.setItem('guestUsername', 'E2E Driver');
    }, settings);
    await browser.refresh();
    await waitForAppReady();
    if ((await $('main h1').getText()) !== 'Dashboard') {
        await navigate('/dashboard', 'Dashboard');
    }
    return manifest;
}

/** Records and finalizes one deterministic synthetic telemetry session. */
export async function recordSession(): Promise<void> {
    const heading = await $('main h1').getText();
    if (heading !== 'Live Session') {
        await navigate('/live-session', 'Live Session');
    }

    await $('#start-session-button').click();
    await waitForText('#status-infos', 'ACC');
    await waitForText('#status-infos', 'Barcelona');
    await waitForText('app-live-session', 'Lap 2');
    await $('#start-session-button').click();
    await waitForText('#status-infos', 'Start a new session');
}

/** Makes the next synthetic telemetry connection fail once. */
export async function failNextTelemetryConnection(): Promise<void> {
    await browser.tauri.execute(async ({ core }) =>
        core.invoke('e2e_fail_next_telemetry_connection'),
    );
}

/** Selects a deterministic training-plan state in the isolated E2E database. */
export async function prepareTrainingScenario(
    scenario: TrainingScenario,
): Promise<E2eTrainingScenarioManifest> {
    return (await browser.tauri.execute(
        async ({ core }, selectedScenario) =>
            core.invoke('e2e_prepare_training_scenario', {
                scenario: selectedScenario,
            }),
        scenario,
    )) as E2eTrainingScenarioManifest;
}

/** Restarts the native application and reconnects WebdriverIO to the new process. */
export async function restartApp(): Promise<void> {
    await browser.tauri.execute(async ({ core }) =>
        core.invoke('e2e_shutdown_application'),
    );

    await browser.waitUntil(
        async () => {
            try {
                await fetch('http://127.0.0.1:4445/status');
                return false;
            } catch {
                return true;
            }
        },
        {
            timeout: 10000,
            interval: 100,
            timeoutMsg: 'The E2E application did not stop for restart',
        },
    );

    const restartedApp = spawn(appBinaryPath, [], {
        detached: true,
        env: {
            ...process.env,
            TAURI_WEBDRIVER_PORT: '4445',
        },
        stdio: 'ignore',
        windowsHide: true,
    });
    restartedApp.unref();
    mkdirSync(artifactDirectory, { recursive: true });
    writeFileSync(restartedAppPidPath, String(restartedApp.pid));

    await browser.waitUntil(
        async () => {
            try {
                return (await fetch('http://127.0.0.1:4445/status')).ok;
            } catch {
                return false;
            }
        },
        {
            timeout: 30000,
            interval: 100,
            timeoutMsg: 'The restarted E2E application did not become ready',
        },
    );

    await browser.reloadSession();
    await waitForAppReady();
}

/**
 * Navigates to the specified page and waits for the heading to be displayed.
 */
export async function navigate(
    pathname: string,
    heading: string,
): Promise<void> {
    await $(`a[href="${pathname}"]`).click();
    await browser.waitUntil(
        async () => (await $('main h1').getText()) === heading,
        { timeout: 15000, timeoutMsg: `Expected ${heading} page to load` },
    );
}

/**
 * Waits for the specified text to appear within the element matching the selector.
 */
export async function waitForText(
    selector: string,
    text: string,
): Promise<void> {
    await browser.waitUntil(
        async () => (await $(selector).getText()).includes(text),
        {
            timeout: 15000,
            timeoutMsg: `Expected ${selector} to contain ${text}`,
        },
    );
}

/**
 * Chooses an option from a selector component based on the provided index.
 */
export async function chooseSelectorOption(
    hostSelector: string,
    optionIndex: number,
): Promise<void> {
    const host = $(hostSelector);
    await host.$('.selector-header').click();
    const options = host.$$('.option');
    const optionCount = await options.length;
    if (optionCount <= optionIndex) {
        throw new Error(
            `${hostSelector} exposed ${optionCount} options. Cannot select index ${optionIndex}.`,
        );
    }
    await options[optionIndex].click();
}
