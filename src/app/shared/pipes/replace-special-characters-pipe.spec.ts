import { ReplaceSpecialCharactersPipe } from './replace-special-characters-pipe';

describe('ReplaceSpecialCharactersPipe', () => {
    let pipe: ReplaceSpecialCharactersPipe;

    beforeEach(() => {
        pipe = new ReplaceSpecialCharactersPipe();
    });

    it('replaces special characters and normalizes whitespace', () => {
        expect(pipe.transform('  GT3: Spa-Francorchamps!  ')).toBe(
            'GT3 Spa Francorchamps',
        );
        expect(pipe.transform('one___two\tthree')).toBe('one two three');
    });

    it('returns an empty string when the input has no letters or numbers', () => {
        expect(pipe.transform('*** ---')).toBe('');
    });
});
