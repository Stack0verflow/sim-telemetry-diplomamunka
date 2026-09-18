import { RemoveWhiteSpacePipe } from './remove-white-space-pipe';

describe('RemoveWhiteSpacePipe', () => {
    let pipe: RemoveWhiteSpacePipe;

    beforeEach(() => {
        pipe = new RemoveWhiteSpacePipe();
    });

    it('removes spaces, tabs and line breaks', () => {
        expect(pipe.transform('  Sim\tTelemetry\n App  ')).toBe(
            'SimTelemetryApp',
        );
    });

    it('leaves a string without whitespace unchanged', () => {
        expect(pipe.transform('SimTelemetry')).toBe('SimTelemetry');
    });
});
