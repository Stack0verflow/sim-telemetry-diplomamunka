import { CornerMap } from './corner-map';
import { Lap } from '../interfaces/Lap';
import { CleanedTelemetry, Sample } from '../interfaces/Telemetry';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

describe('CornerMap', () => {
    const service = new CornerMap();

    afterEach(() => clearMocks());

    /**
     * Creates a `Lap` object with the specified parameters.
     * @param id The ID of the lap.
     * @param lapTime The total lap time in milliseconds.
     * @returns A `Lap` object with the specified id and lap time.
     */
    function makeLap(id: string, lapTime: number): Lap {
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

    /**
     * Creates an array of `CleanedTelemetry` objects for the specified lap.
     * @param lapId The ID of the lap.
     * @param throttleAfterBrake The throttle value to use after braking.
     * @param speed The speed value for the telemetry samples.
     * @returns An array of `CleanedTelemetry` objects representing the telemetry for the lap.
     */
    function makeTelemetry(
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
                lap: makeLap('slow', 92000),
                telemetry: makeTelemetry('slow', 1, 90),
            },
            {
                lap: makeLap('fast', 90000),
                telemetry: makeTelemetry('fast', 1, 120),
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
                lap: makeLap('lap', 90000),
                telemetry: makeTelemetry('lap', 0.4),
            },
        ]);

        expect(result.suggestions[0].needsReview).toBeTrue();
        expect(
            result.markers.some((marker) => marker.kind === 'full-throttle'),
        ).toBeFalse();
    });

    it('ignores invalid and out-lap telemetry', () => {
        const invalidLap = { ...makeLap('invalid', 90000), is_valid: false };
        const outLapTelemetry = makeTelemetry('out').map((item) => ({
            ...item,
            lap_type: 'out' as const,
        }));

        expect(
            service.aggregate([
                { lap: invalidLap, telemetry: makeTelemetry('invalid') },
                { lap: makeLap('out', 90000), telemetry: outLapTelemetry },
            ]).loadedLapCount,
        ).toBe(0);
    });

    it('forwards corner-map record commands to Tauri', async () => {
        const calls: Array<{
            command: string;
            payload?: Record<string, unknown>;
        }> = [];

        const record = { spa: [] };
        mockIPC((command, payload) => {
            calls.push({
                command,
                payload: payload as Record<string, unknown> | undefined,
            });
            return command === 'export_corner_map_record'
                ? 'corners.json'
                : record;
        });

        expect(await service.loadRecord()).toEqual(record);
        expect(await service.importRecord()).toEqual(record);
        expect(await service.exportRecord(record)).toBe('corners.json');
        expect(calls).toEqual([
            { command: 'load_corner_map_record', payload: {} },
            { command: 'import_corner_map_record', payload: {} },
            {
                command: 'export_corner_map_record',
                payload: { record },
            },
        ]);
    });

    it('rejects laps with invalid duration or insufficient telemetry', () => {
        const result = service.aggregate([
            {
                lap: makeLap('zero-time', 0),
                telemetry: makeTelemetry('zero-time'),
            },
            {
                lap: makeLap('short', 90000),
                telemetry: makeTelemetry('short').slice(0, 1),
            },
        ]);

        expect(result).toEqual(service.emptyAggregation());
    });

    it('resamples sorted, finite telemetry and clamps pedal values', () => {
        const telemetry = makeTelemetry('lap').slice(0, 2);
        telemetry[0].session.normalized_track_position = 1;
        telemetry[0].physics.brake = 2;
        telemetry[0].physics.throttle = -1;
        telemetry[1].session.normalized_track_position = 0;
        telemetry[1].physics.brake = -1;
        telemetry[1].physics.throttle = 2;

        const samples = service.resample(telemetry);

        expect(samples).toHaveSize(500);
        expect(samples[0]).toEqual({
            position: 0,
            speed: 100,
            brake: 0,
            throttle: 1,
        });
        expect(samples[499]).toEqual({
            position: 1,
            speed: 100,
            brake: 1,
            throttle: 0,
        });
    });

    it('returns no samples when fewer than two valid checkpoints remain', () => {
        const telemetry = makeTelemetry('lap').slice(0, 2);
        telemetry[0].session.normalized_track_position = Number.NaN;
        telemetry[1].physics.speed = Number.POSITIVE_INFINITY;

        expect(service.resample(telemetry)).toEqual([]);
    });

    it('returns no suggestions without sustained braking', () => {
        const samples = Array.from({ length: 10 }, (_, index) => ({
            position: index / 9,
            speed: 100,
            brake: index === 2 ? 0.1 : 0,
            throttle: 0.5,
        }));

        expect(service.detectSuggestions(samples)).toEqual({
            markers: [],
            suggestions: [],
        });
    });

    it('closes a braking zone at the end of available samples', () => {
        const samples = Array.from({ length: 6 }, (_, index) => ({
            position: index / 5,
            speed: 100,
            brake: 1,
            throttle: 0,
        }));

        const result = service.detectSuggestions(samples);

        expect(result.markers).toEqual([{ kind: 'braking', position: 0 }]);
        expect(result.suggestions).toEqual([
            {
                number: 1,
                name: 'Turn 1',
                start: 0,
                end: 1,
                needsReview: true,
            },
        ]);
    });

    it('interpolates at boundaries and between checkpoints', () => {
        const samples: Sample[] = [
            { position: 0, speed: 100, brake: 0, throttle: 1 },
            { position: 1, speed: 200, brake: 1, throttle: 0 },
        ];

        expect(service.interpolate(samples, -0.1, 'speed')).toBe(100);
        expect(service.interpolate(samples, 1.1, 'speed')).toBe(200);
        expect(service.interpolate(samples, 0.25, 'speed')).toBe(125);
    });

    it('creates averaged value segments', () => {
        const samples: Sample[] = Array.from({ length: 500 }, (_, index) => ({
            position: index / 499,
            speed: 100,
            brake: 0.5,
            throttle: 0.75,
        }));

        const segments = service.toSegments(samples, 'throttle');

        expect(segments).toHaveSize(100);
        expect(segments[0]).toEqual({ start: 0, end: 0.01, value: 0.75 });
        expect(segments[99]).toEqual({ start: 0.99, end: 1, value: 0.75 });
    });

    it('checks sustained predicates and clamps values', () => {
        const samples: Sample[] = [
            { position: 0, speed: 0, brake: 1, throttle: 0 },
            { position: 0.5, speed: 0, brake: 1, throttle: 0 },
        ];

        expect(
            service.isSustained(samples, 0, 2, (sample) => sample.brake > 0),
        ).toBeTrue();
        expect(
            service.isSustained(samples, 1, 2, (sample) => sample.brake > 0),
        ).toBeFalse();
        expect(service.clamp(-1, 0, 1)).toBe(0);
        expect(service.clamp(0.5, 0, 1)).toBe(0.5);
        expect(service.clamp(2, 0, 1)).toBe(1);
    });
});
