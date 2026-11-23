import { navigate, resetApp, waitForAppReady } from '../support/app.js';

describe('navigation and routing', () => {
    beforeEach(async () => {
        await resetApp();
    });

    it('navigates to every primary desktop page', async () => {
        const routes = [
            ['/dashboard', 'Dashboard'],
            ['/lap-comparison', 'Lap Comparison'],
            ['/live-session', 'Live Session'],
            ['/sessions', 'Session History'],
            ['/settings', 'Settings'],
            ['/setups', 'Setup Manager'],
            ['/training', 'AI Coach'],
        ] as const;

        for (const [pathname, heading] of routes) {
            await navigate(pathname, heading);
            expect(await browser.getUrl()).toContain(pathname);
        }
    });

    it('loads a deep link and redirects an unknown route to the dashboard', async () => {
        const applicationUrl = new URL(await browser.getUrl());

        applicationUrl.pathname = '/sessions';
        await browser.url(applicationUrl.toString());
        await waitForAppReady();
        expect(await $('main h1').getText()).toBe('Session History');

        applicationUrl.pathname = '/missing-e2e-route';
        await browser.url(applicationUrl.toString());
        await waitForAppReady();
        expect(await $('main h1').getText()).toBe('Dashboard');
        expect(await browser.getUrl()).toContain('/dashboard');
    });
});
