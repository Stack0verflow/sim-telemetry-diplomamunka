import { TrackMap } from './track-map';

describe('TrackMap', () => {
    const service = new TrackMap();

    it('applies offsets and clockwise direction', () => {
        expect(service.getPathPosition(0.25, false, 0.1)).toBeCloseTo(0.35);
        expect(service.getPathPosition(0.25, true, 0.1)).toBeCloseTo(0.85);
    });

    it('round-trips telemetry and path positions', () => {
        for (const clockwise of [true, false]) {
            const pathPosition = service.getPathPosition(0.42, clockwise, 0.87);
            expect(
                service.getTelemetryPosition(pathPosition, clockwise, 0.87),
            ).toBeCloseTo(0.42);
        }
    });

    it('normalizes values outside of the lap range', () => {
        expect(service.normalizePosition(1.2)).toBeCloseTo(0.2);
        expect(service.normalizePosition(-0.2)).toBeCloseTo(0.8);
    });
});
