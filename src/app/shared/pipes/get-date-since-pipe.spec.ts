import { GetDateSincePipe } from './get-date-since-pipe';

describe('GetDateSincePipe', () => {
    let pipe: GetDateSincePipe;
    const now = new Date('2026-01-15T12:00:00.000Z');

    beforeEach(() => {
        jasmine.clock().install();
        jasmine.clock().mockDate(now);
        pipe = new GetDateSincePipe();
    });

    afterEach(() => {
        jasmine.clock().uninstall();
    });

    function dateSecondsAgo(seconds: number): string {
        return new Date(now.getTime() - seconds * 1000).toISOString();
    }

    it('returns an empty string when no date is provided', () => {
        expect(pipe.transform('')).toBe('');
    });

    it('describes dates less than a minute ago as current', () => {
        expect(pipe.transform(dateSecondsAgo(30))).toBe('Just now');
        expect(pipe.transform(dateSecondsAgo(30), true)).toBe('Now');
    });

    it('formats elapsed minutes', () => {
        expect(pipe.transform(dateSecondsAgo(60))).toBe('1 minute ago');
        expect(pipe.transform(dateSecondsAgo(120))).toBe('2 minutes ago');
        expect(pipe.transform(dateSecondsAgo(120), true, false)).toBe('2m');
    });

    it('formats elapsed hours', () => {
        expect(pipe.transform(dateSecondsAgo(3600))).toBe('1 hour ago');
        expect(pipe.transform(dateSecondsAgo(7200), true)).toBe('2h ago');
    });

    it('formats elapsed days', () => {
        expect(pipe.transform(dateSecondsAgo(86400))).toBe('1 day ago');
        expect(pipe.transform(dateSecondsAgo(2 * 86400))).toBe('2 days ago');
        expect(pipe.transform(dateSecondsAgo(2 * 86400), true)).toBe('2d ago');
    });

    it('formats elapsed weeks', () => {
        expect(pipe.transform(dateSecondsAgo(7 * 86400))).toBe('1 week ago');
        expect(pipe.transform(dateSecondsAgo(14 * 86400))).toBe('2 weeks ago');
        expect(pipe.transform(dateSecondsAgo(14 * 86400), true)).toBe('2w ago');
    });

    it('formats elapsed months', () => {
        expect(pipe.transform(dateSecondsAgo(30 * 86400))).toBe('1 month ago');
        expect(pipe.transform(dateSecondsAgo(60 * 86400))).toBe('2 months ago');
        expect(pipe.transform(dateSecondsAgo(60 * 86400), true)).toBe(
            '2mo ago',
        );
    });

    it('formats elapsed years', () => {
        expect(pipe.transform(dateSecondsAgo(365 * 86400))).toBe('1 year ago');
        expect(pipe.transform(dateSecondsAgo(2 * 365 * 86400))).toBe(
            '2 years ago',
        );
        expect(pipe.transform(dateSecondsAgo(2 * 365 * 86400), true)).toBe(
            '2y ago',
        );
    });
});
