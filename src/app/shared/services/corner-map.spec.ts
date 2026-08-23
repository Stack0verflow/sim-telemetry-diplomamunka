import { CornerMap } from './corner-map';
import { Lap } from '../interfaces/Lap';
import { CleanedTelemetry } from '../interfaces/Telemetry';

describe('CornerMap', () => {
    const service = new CornerMap();

    function createLap(id: string, lapTime: number): Lap {
        return {
            id,
            session_id: 'session',
            lap_number: 1,
            lap_time: lapTime,
            sector1_time: 1,
            sector2_time: 1,
            sector3_time: 1,
            is_valid: true,
            track_conditions: 'dry',
            weather: 'clear',
            air_temperature: 20,
            track_temperature: 30,
            grip_level: 'medium',
            rubber_level: 0.8,
            wind_speed: 0,
            wind_direction: 'n',
        };
    }

    function createTelemetry(
        lapId: string,
        throttleAfterBrake: number = 1,
        speed: number = 100,
    ): CleanedTelemetry[] {
        return [
            [0, 0, 1],
            [0.2, 0, 1],
            [0.3, 0.5, 0],
            [0.45, 0.5, 0.2],
            [0.55, 0, throttleAfterBrake],
            [0.7, 0, throttleAfterBrake],
            [1, 0, throttleAfterBrake],
        ].map(
            ([position, brake, throttle], index) =>
                ({
                    timestamp: index * 100,
                    lap_id: lapId,
                    session_id: 'session',
                    lap_type: 'timed',
                    session: { normalized_track_position: position },
                    physics: { speed, brake, throttle },
                    static_info: {},
                }) as CleanedTelemetry,
        );
    }

    it('resamples laps, selects the fastest, and detects input markers', () => {
        const result = service.aggregate([
            {
                lap: createLap('slow', 92000),
                telemetry: createTelemetry('slow', 1, 90),
            },
            {
                lap: createLap('fast', 90000),
                telemetry: createTelemetry('fast', 1, 120),
            },
        ]);

        expect(result.loadedLapCount).toBe(2);
        expect(result.fastestLapId).toBe('fast');
        expect(result.speedSegments).toHaveSize(100);
        expect(result.brakeSegments).toHaveSize(100);
        expect(result.suggestions.length).toBeGreaterThan(0);
        expect(result.suggestions[0].needsReview).toBeFalse();
        expect(
            result.markers.some((marker) => marker.kind === 'braking'),
        ).toBeTrue();
        expect(
            result.markers.some((marker) => marker.kind === 'full-throttle'),
        ).toBeTrue();
    });

    it('flags a suggestion when full throttle is not recovered', () => {
        const result = service.aggregate([
            {
                lap: createLap('lap', 90000),
                telemetry: createTelemetry('lap', 0.4),
            },
        ]);

        expect(result.suggestions[0].needsReview).toBeTrue();
        expect(
            result.markers.some((marker) => marker.kind === 'full-throttle'),
        ).toBeFalse();
    });

    it('ignores invalid and out-lap telemetry', () => {
        const invalidLap = { ...createLap('invalid', 90000), is_valid: false };
        const outLapTelemetry = createTelemetry('out').map((item) => ({
            ...item,
            lap_type: 'out' as const,
        }));

        expect(
            service.aggregate([
                { lap: invalidLap, telemetry: createTelemetry('invalid') },
                { lap: createLap('out', 90000), telemetry: outLapTelemetry },
            ]).loadedLapCount,
        ).toBe(0);
    });
});
