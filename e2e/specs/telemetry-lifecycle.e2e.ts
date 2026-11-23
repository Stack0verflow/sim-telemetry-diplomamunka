import {
    navigate,
    recordSession,
    resetApp,
    restartApp,
    waitForText,
} from '../support/app.js';

describe('telemetry lifecycle', () => {
    beforeEach(async () => {
        await resetApp();
    });

    it('discards an interrupted recording and can record after restart', async () => {
        await navigate('/live-session', 'Live Session');
        await $('#start-session-button').click();
        await waitForText('#status-infos', 'ACC');
        await waitForText('app-live-session', 'Lap 2');

        await restartApp();

        await navigate('/sessions', 'Session History');
        await waitForText('#session-counter', '2 of 2 sessions');

        await recordSession();
        await navigate('/sessions', 'Session History');
        await waitForText('#session-counter', '3 of 3 sessions');
    });
});
