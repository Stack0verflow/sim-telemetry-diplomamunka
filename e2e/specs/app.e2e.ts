import {
    chooseSelectorOption,
    failNextTelemetryConnection,
    navigate,
    prepareTrainingScenario,
    recordSession,
    resetApp,
    restartApp,
    waitForText,
    type E2eFixtureManifest,
} from '../support/app.js';

describe('desktop journeys', () => {
    let fixture: E2eFixtureManifest;

    beforeEach(async () => {
        fixture = await resetApp();
    });

    it('starts on the dashboard and persists appearance settings', async () => {
        expect(await $('main h1').getText()).toBe('Dashboard');
        expect(await $('#installed-games').getText()).toContain('ACC');
        expect(await $('#summary-data').getText()).toContain('Barcelona');
        expect(await $('#quick-stats-data').getText()).toContain('2');
        expect(await $('html').getAttribute('data-theme')).toBe('dark');

        await navigate('/settings', 'Settings');
        await $('[data-testid="theme-light"]').click();
        await $('#save-settings-button').click();
        await browser.refresh();
        await $('#startup-loading').waitForExist({
            reverse: true,
            timeout: 30000,
        });

        expect(await $('html').getAttribute('data-theme')).toBe('light');
        expect(
            await $('[data-testid="theme-light"]').getAttribute('class'),
        ).toContain('selected');
    });

    it('records consecutive sessions without leaking recorder state', async () => {
        await recordSession();
        await recordSession();

        await navigate('/sessions', 'Session History');
        await waitForText('#session-counter', '4 of 4 sessions');
    });

    it('recovers after a telemetry connection failure', async () => {
        await failNextTelemetryConnection();
        await navigate('/live-session', 'Live Session');
        await $('#start-session-button').click();

        await waitForText('body', 'Synthetic E2E telemetry connection failure');
        await waitForText('#status-infos', 'Start a new session');

        await recordSession();
        await navigate('/sessions', 'Session History');
        await waitForText('#session-counter', '3 of 3 sessions');
    });

    it('reviews analyzed sessions and compares compatible laps', async () => {
        await navigate('/sessions', 'Session History');
        const session = $(
            `[data-testid="session-${fixture.primarySessionId}"]`,
        );
        await session.$('#analysis-button').click();
        await waitForText('main h1', 'Session Analysis');
        await waitForText('#overall-scores', 'Overall Skill Score');
        expect(await $('body').getText()).toContain('Brake release varies');

        await navigate('/lap-comparison', 'Lap Comparison');
        await chooseSelectorOption('[data-testid="lap-a-session"]', 1);
        await chooseSelectorOption('[data-testid="lap-b-session"]', 1);
        await $('#lap-segments-comparison').waitForDisplayed({
            timeout: 20000,
        });
        expect(await $$('#lap-segments-comparison .lap-info').length).toBe(2);
        expect(await $$('apx-chart').length).toBeGreaterThan(0);
    });

    it('selects and compares two stored setups', async () => {
        await navigate('/setups', 'Setup Manager');
        await $(`[data-testid="setup-row-${fixture.primarySetupId}"]`).click();
        await $(
            `[data-setup-id="${fixture.primarySetupId}"] button[title="Add to comparison"]`,
        ).click();
        await $(
            `[data-testid="setup-row-${fixture.comparisonSetupId}"]`,
        ).click();
        await $(
            `[data-setup-id="${fixture.comparisonSetupId}"] button[title="Add to comparison"]`,
        ).click();
        await $('#compare-setups-button').click();

        await waitForText('main h1', 'Setup Comparison');
        expect(await $$('.setup-card').length).toBe(2);
        await $('#show-differences input[type="checkbox"]').click();
        await waitForText('#show-differences', 'Differences highlighted');
        await $('.value-different').waitForExist({
            timeoutMsg: 'Expected differing setup values to be highlighted',
        });
    });

    it('loads and cancels the persisted training plan', async () => {
        await navigate('/training', 'AI Coach');
        await waitForText('.training-card', 'Braking Consistency Builder');
        await waitForText('.training-card', '1 of 2 completed');
        await waitForText('.training-card', 'Repeatability run');

        await $('#cancel-plan-button').click();
        await $('#confirm-button').click();
        await waitForText('.training-card', 'No training in progress');
        await browser.refresh();
        await $('#startup-loading').waitForExist({
            reverse: true,
            timeout: 30000,
        });
        await waitForText('.training-card', 'No training in progress');
    });

    it('generates and persists a training plan', async () => {
        expect(await prepareTrainingScenario('empty')).toEqual({
            planStatus: 'cancelled',
            completedWorkouts: 1,
        });
        await navigate('/training', 'AI Coach');
        await waitForText('.training-card', 'No training in progress');

        await $('[data-testid="generate-training-plan"]').click();
        const firstFocus = $('[data-testid^="training-focus-"]');
        await firstFocus.waitForDisplayed();
        await firstFocus.click();
        await $('[data-testid="confirm-training-plan"]').click();

        await waitForText('.training-card', 'Workout Progress');
        await waitForText('.training-card', '0 of');
        await browser.refresh();
        await waitForText('.training-card', 'Workout Progress');
    });

    it('persists settings and sessions across a native application restart', async () => {
        await navigate('/settings', 'Settings');
        await $('[data-testid="theme-light"]').click();
        await $('#save-settings-button').click();
        await recordSession();

        await restartApp();

        expect(await $('html').getAttribute('data-theme')).toBe('light');
        await navigate('/sessions', 'Session History');
        await waitForText('#session-counter', '3 of 3 sessions');
    });
});
