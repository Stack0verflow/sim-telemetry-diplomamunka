import { Injectable } from '@angular/core';
import { environment } from '../../../environments/environment';
import { TrackPathSegment } from '../types/TrackLayoutDisplay';

export interface TrackMapPoint {
    x: number;
    y: number;
}

@Injectable({ providedIn: 'root' })
export class TrackMap {
    getLayoutOffset(trackName: string): number {
        return (
            environment.layoutOffsets.find((o) => o.trackName === trackName)
                ?.offset ?? 0
        );
    }

    normalizePosition(position: number): number {
        return ((position % 1) + 1) % 1;
    }

    getPathPosition(
        position: number,
        isClockwise: boolean,
        layoutOffset: number,
    ): number {
        const directionalPosition = isClockwise ? 1 - position : position;
        return this.normalizePosition(directionalPosition + layoutOffset);
    }

    getTelemetryPosition(
        pathPosition: number,
        isClockwise: boolean,
        layoutOffset: number,
    ): number {
        const directionalPosition = this.normalizePosition(
            pathPosition - layoutOffset,
        );

        return isClockwise
            ? this.normalizePosition(1 - directionalPosition)
            : directionalPosition;
    }

    getPoint(
        path: SVGPathElement,
        position: number,
        isClockwise: boolean,
        layoutOffset: number,
    ): TrackMapPoint {
        const pathPosition = this.getPathPosition(
            position,
            isClockwise,
            layoutOffset,
        );
        const point = path.getPointAtLength(
            pathPosition * path.getTotalLength(),
        );

        return { x: point.x, y: point.y };
    }

    getSegmentDashArray(
        path: SVGPathElement | undefined,
        segment: TrackPathSegment,
    ): string {
        const trackLength = path?.getTotalLength() ?? 0;
        const segmentLength = (segment.end - segment.start) * trackLength;

        return `${segmentLength} ${trackLength}`;
    }

    getSegmentDashOffset(
        path: SVGPathElement | undefined,
        segment: TrackPathSegment,
        isClockwise: boolean,
        layoutOffset: number,
    ): number {
        const trackLength = path?.getTotalLength() ?? 0;
        const segmentStart = isClockwise ? 1 - segment.end : segment.start;
        const offsetStart = this.normalizePosition(segmentStart + layoutOffset);

        return -(offsetStart * trackLength);
    }
}
