import { LapTimeFormatPipe } from './lap-time-format-pipe';

describe('LapTimeFormatPipe', () => {
    let pipe: LapTimeFormatPipe;

    beforeEach(() => {
        pipe = new LapTimeFormatPipe();
    });

    it('returns an empty string for zero and negative lap times', () => {
        expect(pipe.transform(0)).toBe('');
        expect(pipe.transform(-1000)).toBe('');
    });

    it('formats milliseconds as minutes, seconds, and milliseconds', () => {
        expect(pipe.transform(83456)).toBe('1:23.456');
        expect(pipe.transform(5007)).toBe('0:05.007');
    });

    it('rounds fractional milliseconds before formatting', () => {
        expect(pipe.transform(999.6)).toBe('0:01.000');
        expect(pipe.transform(0.4)).toBe('');
    });
});
