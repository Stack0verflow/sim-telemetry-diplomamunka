import {
    navigate,
    resetApp,
    waitForAppReady,
    waitForText,
    type E2eFixtureManifest,
} from '../support/app.js';

describe('setup management', () => {
    let fixture: E2eFixtureManifest;

    beforeEach(async () => {
        fixture = await resetApp();
        await navigate('/setups', 'Setup Manager');
    });

    it('persists a favorite setup across a page reload', async () => {
        const setupRow = `[data-testid="setup-row-${fixture.primarySetupId}"]`;
        await $(setupRow).click();
        await $(
            `[data-setup-id="${fixture.primarySetupId}"] button[title="Add to favorites"]`,
        ).click();

        await browser.refresh();
        await waitForAppReady();
        await $(setupRow).click();

        await $(
            `[data-setup-id="${fixture.primarySetupId}"] button[title="Remove from favorites"]`,
        ).waitForDisplayed();
        expect(await $(setupRow).getText()).toContain('favorite');
    });

    it('removes a setup from the current manager view', async () => {
        const setupRow = `[data-testid="setup-row-${fixture.comparisonSetupId}"]`;
        await $(setupRow).click();
        await $(
            `[data-setup-id="${fixture.comparisonSetupId}"] button[title="Delete setup"]`,
        ).click();

        await $(setupRow).waitForExist({ reverse: true });
        await waitForText('#setup-counter', 'Showing 1 of 1 setups');
    });
});
