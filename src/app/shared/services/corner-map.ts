import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import {
    AggregatedCornerMapTelemetry,
    CornerMapRecord,
    EditableCornerDefinition,
    TrackMapMarker,
    TrackMapValueSegment,
} from '../interfaces/CornerMap';
import {
    CleanedTelemetry,
    LapTelemetryInput,
    Sample,
} from '../interfaces/Telemetry';

const SAMPLE_COUNT = 500;
const SEGMENT_COUNT = 100;
const BRAKE_THRESHOLD = 0.08;
const BRAKE_SUSTAIN_SAMPLES = 3; // number of samples that must be sustained to consider it a braking zone
const FULL_THROTTLE_THRESHOLD = 0.9;
const THROTTLE_SUSTAIN_SAMPLES = 5; // number of samples that must be sustained to consider it a full throttle zone

@Injectable({ providedIn: 'root' })
export class CornerMap {
    loadRecord(): Promise<CornerMapRecord> {
        return invoke('load_corner_map_record');
    }

    importRecord(): Promise<CornerMapRecord | null> {
        return invoke('import_corner_map_record');
    }

    exportRecord(record: CornerMapRecord): Promise<string | null> {
        return invoke('export_corner_map_record', { record });
    }

    // aggregate telemetry from multiple laps into a single corner map representation
    aggregate(inputs: LapTelemetryInput[]): AggregatedCornerMapTelemetry {
        // filter out any invalid laps or telemetry, and resample the remaining telemetry
        const filteredData = inputs
            .filter(
                ({ lap, telemetry }) =>
                    lap.is_valid &&
                    lap.lap_time > 0 &&
                    telemetry.length >= 2 &&
                    telemetry.every((item) => item.lap_type === 'timed'),
            )
            .map((input) => ({
                ...input,
                samples: this.resample(input.telemetry),
            }))
            // filter out any inputs that didn't have enough valid telemetry to resample
            .filter((input) => input.samples.length === SAMPLE_COUNT);

        if (filteredData.length === 0) {
            return this.emptyAggregation();
        }

        // select the fastest lap from the filtered data
        const fastestLapData = [...filteredData].sort(
            (a, b) => a.lap.lap_time - b.lap.lap_time,
        )[0];

        // calculate the average of all filtered laps, to be used for brake and throttle segments
        const averages = Array.from({ length: SAMPLE_COUNT }, (_, index) => ({
            position: index / (SAMPLE_COUNT - 1),
            speed:
                filteredData.reduce(
                    (sum, input) => sum + input.samples[index].speed,
                    0,
                ) / filteredData.length,
            brake:
                filteredData.reduce(
                    (sum, input) => sum + input.samples[index].brake,
                    0,
                ) / filteredData.length,
            throttle:
                filteredData.reduce(
                    (sum, input) => sum + input.samples[index].throttle,
                    0,
                ) / filteredData.length,
        }));

        const { markers, suggestions } = this.detectSuggestions(averages);

        return {
            speedSegments: this.toSegments(fastestLapData.samples, 'speed'),
            brakeSegments: this.toSegments(averages, 'brake'),
            throttleSegments: this.toSegments(averages, 'throttle'),
            markers,
            suggestions,
            fastestLapId: fastestLapData.lap.id,
            loadedLapCount: filteredData.length,
        };
    }

    // resample telemetry to a fixed number of samples, evenly spaced by normalized track position
    resample(telemetry: CleanedTelemetry[]): Sample[] {
        const checkpoints = telemetry
            .map((item) => ({
                position: item.session.normalized_track_position,
                speed: item.physics.speed,
                brake: this.clamp(item.physics.brake, 0, 1),
                throttle: this.clamp(item.physics.throttle, 0, 1),
            }))
            .filter(
                (item) =>
                    Number.isFinite(item.position) &&
                    item.position >= 0 &&
                    item.position <= 1 &&
                    Number.isFinite(item.speed) &&
                    Number.isFinite(item.brake) &&
                    Number.isFinite(item.throttle),
            )
            .sort((a, b) => a.position - b.position);

        if (checkpoints.length < 2) {
            return [];
        }

        return Array.from({ length: SAMPLE_COUNT }, (_, index) => {
            const position = index / (SAMPLE_COUNT - 1);
            return {
                position,
                speed: this.interpolate(checkpoints, position, 'speed'),
                brake: this.interpolate(checkpoints, position, 'brake'),
                throttle: this.interpolate(checkpoints, position, 'throttle'),
            };
        });
    }

    detectSuggestions(samples: Sample[]): {
        markers: TrackMapMarker[];
        suggestions: EditableCornerDefinition[];
    } {
        const zones: Array<{ start: number; end: number }> = [];
        let index = 0;

        while (index < samples.length) {
            // if the current sample is not a sustained braking sample, skip to the next sample,
            // as we want to ignore any brief braking events that don't meet the threshold
            if (
                !this.isSustained(
                    samples,
                    index,
                    BRAKE_SUSTAIN_SAMPLES,
                    (sample) => sample.brake >= BRAKE_THRESHOLD,
                )
            ) {
                index++;
                continue;
            }

            const start = index;
            index += BRAKE_SUSTAIN_SAMPLES;
            while (index < samples.length) {
                // if the brake has remained below the threshold for a sustained number of samples,
                // we consider the braking zone to have ended
                if (
                    this.isSustained(
                        samples,
                        index,
                        BRAKE_SUSTAIN_SAMPLES,
                        (sample) => sample.brake < BRAKE_THRESHOLD,
                    )
                ) {
                    break;
                }
                index++;
            }

            // store the detected zone
            zones.push({ start, end: Math.max(start + 1, index - 1) });
        }

        const suggestions: EditableCornerDefinition[] = [];
        const markers: TrackMapMarker[] = [];

        zones.forEach((zone, zoneIndex) => {
            const nextStart = zones[zoneIndex + 1]?.start ?? samples.length;
            let fullThrottleIndex = -1;
            for (
                let candidate = zone.end + 1;
                candidate < nextStart;
                candidate++
            ) {
                // if the throttle has remained above the threshold for a sustained number of samples,
                // the full throttle phase has started
                if (
                    this.isSustained(
                        samples,
                        candidate,
                        THROTTLE_SUSTAIN_SAMPLES,
                        (sample) => sample.throttle >= FULL_THROTTLE_THRESHOLD,
                    )
                ) {
                    fullThrottleIndex = candidate;
                    break;
                }
            }

            const start = samples[zone.start].position;
            const fallbackEnd =
                samples[Math.min(zone.end, samples.length - 1)].position;
            const end =
                fullThrottleIndex >= 0
                    ? samples[fullThrottleIndex].position
                    : fallbackEnd;

            markers.push({ kind: 'braking', position: start });

            if (fullThrottleIndex >= 0) {
                markers.push({ kind: 'full-throttle', position: end });
            }

            suggestions.push({
                number: zoneIndex + 1,
                name: `Turn ${zoneIndex + 1}`,
                start,
                end: Math.max(end, start + 1 / (SAMPLE_COUNT - 1)),
                needsReview: fullThrottleIndex < 0,
            });
        });

        return { markers, suggestions };
    }

    // converts a list of samples into a list of value segments
    toSegments(
        samples: Sample[],
        key: 'speed' | 'brake' | 'throttle',
    ): TrackMapValueSegment[] {
        return Array.from({ length: SEGMENT_COUNT }, (_, index) => {
            const sampleStart = Math.floor(
                (index / SEGMENT_COUNT) * samples.length,
            );

            const sampleEnd = Math.max(
                sampleStart + 1,
                Math.floor(((index + 1) / SEGMENT_COUNT) * samples.length),
            );

            // the list of values for the current segment
            const values = samples
                .slice(sampleStart, sampleEnd)
                .map((sample) => sample[key]);

            // return the average value for the current segment, along with its start and end positions
            return {
                start: index / SEGMENT_COUNT,
                end: (index + 1) / SEGMENT_COUNT,
                value:
                    values.reduce((sum, value) => sum + value, 0) /
                    values.length,
            };
        });
    }

    // interpolates a value at a given position from a list of checkpoints
    interpolate(
        checkpoints: Sample[],
        position: number,
        key: 'speed' | 'brake' | 'throttle',
    ): number {
        if (position <= checkpoints[0].position) {
            return checkpoints[0][key];
        }

        const last = checkpoints[checkpoints.length - 1];

        if (position >= last.position) {
            return last[key];
        }

        // find the two checkpoints that surround the given position and interpolate between them
        for (let index = 1; index < checkpoints.length; index++) {
            const next = checkpoints[index];
            if (position <= next.position) {
                const previous = checkpoints[index - 1];
                const distance = next.position - previous.position;

                // return the next value if the distance is less than or equal to zero to avoid division by zero
                if (distance <= 0) {
                    return next[key];
                }

                const progress = (position - previous.position) / distance;

                // return the interpolated value between the previous and next checkpoints
                return previous[key] + (next[key] - previous[key]) * progress;
            }
        }

        // fallback to the last value if no interpolation was possible
        return last[key];
    }

    // returns whether the predicate is satisfied for a sustained number of samples starting at the given index
    isSustained(
        samples: Sample[],
        start: number,
        count: number,
        predicate: (sample: Sample) => boolean,
    ): boolean {
        return (
            start + count <= samples.length &&
            samples.slice(start, start + count).every(predicate)
        );
    }

    clamp(value: number, minimum: number, maximum: number): number {
        return Math.min(Math.max(value, minimum), maximum);
    }

    emptyAggregation(): AggregatedCornerMapTelemetry {
        return {
            speedSegments: [],
            brakeSegments: [],
            throttleSegments: [],
            markers: [],
            suggestions: [],
            fastestLapId: null,
            loadedLapCount: 0,
        };
    }
}
