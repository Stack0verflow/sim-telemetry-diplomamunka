import {
    navigate,
    prepareTrainingScenario,
    recordSession,
    resetApp,
    waitForAppReady,
    waitForText,
} from '../support/app.js';

async function waitForPersistedTrainingText(text: string): Promise<void> {
    await browser.waitUntil(
        async () => {
            await browser.refresh();
            await waitForAppReady();
            return (await $('.training-card').getText()).includes(text);
        },
        {
            timeout: 30000,
            interval: 500,
            timeoutMsg: `Expected persisted training state to contain ${text}`,
        },
    );
}

describe('training progression', () => {
    beforeEach(async () => {
        await resetApp();
    });

    it('completes the next workout from a qualifying recorded session', async () => {
        expect(await prepareTrainingScenario('pending')).toEqual({
            planStatus: 'in progress',
            completedWorkouts: 0,
        });
        await recordSession();
        await navigate('/training', 'AI Coach');

        await waitForPersistedTrainingText('1 of 2 completed');
        await waitForText('.training-card', 'Repeatability run');
    });

    it('finishes a plan, displays its review, and persists dismissal', async () => {
        expect(await prepareTrainingScenario('nearly_complete')).toEqual({
            planStatus: 'in progress',
            completedWorkouts: 1,
        });
        await recordSession();
        await navigate('/training', 'AI Coach');

        await waitForPersistedTrainingText('All Workouts');
        await waitForText('.training-card', 'Braking Consistency Builder');
        await $('#dismiss-review-button').click();
        await waitForText('.training-card', 'No training in progress');

        await browser.refresh();
        await waitForAppReady();
        await waitForText('.training-card', 'No training in progress');
    });
});
