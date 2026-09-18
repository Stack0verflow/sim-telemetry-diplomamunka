import { CapitalizePipe } from './capitalize-pipe';

describe('CapitalizePipe', () => {
    let pipe: CapitalizePipe;

    beforeEach(() => {
        pipe = new CapitalizePipe();
    });

    it('returns an empty string for missing or empty values', () => {
        expect(pipe.transform(null)).toBe('');
        expect(pipe.transform(undefined)).toBe('');
        expect(pipe.transform('')).toBe('');
    });

    it('capitalizes only the first character', () => {
        expect(pipe.transform('telemetry')).toBe('Telemetry');
        expect(pipe.transform('rACING')).toBe('RACING');
        expect(pipe.transform('a')).toBe('A');
    });
});
