import { TrackMap } from './track-map';

describe('TrackMap', () => {
    const service = new TrackMap();

    it('returns configured layout offsets and falls back to zero', () => {
        expect(service.getLayoutOffset('spa')).toBe(0.052);
        expect(service.getLayoutOffset('unknown-track')).toBe(0);
    });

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

    it('gets a point at the mapped path length', () => {
        const path = {
            getTotalLength: jasmine.createSpy().and.returnValue(200),
            getPointAtLength: jasmine
                .createSpy()
                .and.callFake((length: number) => ({ x: length, y: 25 })),
        } as unknown as SVGPathElement;

        const point = service.getPoint(path, 0.25, false, 0.1);

        expect(point.x).toBeCloseTo(70);
        expect(point.y).toBe(25);
        expect(path.getPointAtLength).toHaveBeenCalled();
        expect(
            (path.getPointAtLength as jasmine.Spy).calls.mostRecent().args[0],
        ).toBeCloseTo(70);
    });

    it('builds segment dash arrays with and without a path', () => {
        const path = {
            getTotalLength: () => 200,
        } as unknown as SVGPathElement;
        const segment = { start: 0.25, end: 0.5, value: 1 };

        expect(service.getSegmentDashArray(path, segment)).toBe('50 200');
        expect(service.getSegmentDashArray(undefined, segment)).toBe('0 0');
    });

    it('calculates clockwise and counter-clockwise segment offsets', () => {
        const path = {
            getTotalLength: () => 200,
        } as unknown as SVGPathElement;
        const segment = { start: 0.2, end: 0.4, value: 1 };

        expect(
            service.getSegmentDashOffset(path, segment, false, 0.1),
        ).toBeCloseTo(-60);
        expect(
            service.getSegmentDashOffset(path, segment, true, 0.1),
        ).toBeCloseTo(-140);
        expect(
            service.getSegmentDashOffset(undefined, segment, false, 0.1),
        ).toBe(-0);
    });
});
