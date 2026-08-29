import { Injectable } from '@angular/core';
import { Setup } from '../interfaces/Setup';
import { MatSnackBar } from '@angular/material/snack-bar';
import { AnalysisFeedbackGroup } from '../interfaces/AnalysisFeedback';
import { ChallengeType, DailyChallenge } from '../interfaces/DailyChallenge';
import { TrackLayoutSVG } from '../interfaces/TrackLayoutSVG';

type SvgPoint = {
    x: number;
    y: number;
};

type SvgPathSegment = {
    command: 'M' | 'L' | 'C' | 'Z';
    points: SvgPoint[];
};

@Injectable({
    providedIn: 'root',
})
export class Common {
    constructor(private snackBar: MatSnackBar) {}

    openSnackBar(
        message: string,
        panelType: string = 'info',
        actionText: string = 'Close',
        duration: number = 3000,
    ) {
        this.snackBar.open(message, actionText, {
            duration: duration,
            verticalPosition: 'top',
            horizontalPosition: 'center',
            panelClass: `snackbar-${panelType}`,
        });
    }

    formatMsToHoursMinutesAndSeconds(
        timeInMillis: number,
        useColonDelimeter: boolean = true,
    ): string {
        if (!timeInMillis || timeInMillis <= 0) {
            return useColonDelimeter ? '00:00:00' : '0h 0m 0s';
        }

        const timeInSeconds = Math.floor(timeInMillis / 1000);
        const hours = Math.floor(timeInSeconds / 3600);
        const minutes = Math.floor((timeInSeconds % 3600) / 60);
        const seconds = timeInSeconds % 60;

        if (useColonDelimeter) {
            return (
                `${hours.toString().padStart(2, '0')}:` +
                `${minutes.toString().padStart(2, '0')}:` +
                `${seconds.toString().padStart(2, '0')}`
            );
        }

        return `${hours}h ${minutes}m ${seconds}s`;
    }

    formatMillisecondsToLapTime(
        lapTimeInMillis: number,
        hideZeroValues: boolean = false,
    ): string {
        const roundedLapTimeInMillis = Math.round(lapTimeInMillis);

        if (roundedLapTimeInMillis <= 0) {
            return '';
        }

        const timeInSeconds = Math.floor(roundedLapTimeInMillis / 1000);
        const minutes = Math.floor(timeInSeconds / 60);
        const seconds = timeInSeconds % 60;
        const millis = roundedLapTimeInMillis % 1000;

        if (hideZeroValues && minutes === 0) {
            return `${seconds.toString().padStart(2, '0')}.${millis.toString().padStart(3, '0')}`;
        }

        return `${minutes}:${seconds.toString().padStart(2, '0')}.${millis.toString().padStart(3, '0')}`;
    }

    formatCarIdToCarName(carId: string): string {
        return carId.replaceAll('_', ' ').replaceAll('gt', 'GT');
    }

    getFavoriteSetups(): string[] {
        return JSON.parse(localStorage.getItem('favoriteSetups') ?? '[]') || [];
    }

    setFavoriteSetups(setupIds: string[]): void {
        localStorage.setItem('favoriteSetups', JSON.stringify(setupIds));
    }

    getSetupsToCompare(): Setup[] {
        return (
            JSON.parse(localStorage.getItem('setupsToCompare') ?? '[]') || []
        );
    }

    setSetupsToCompare(setups: Setup[]): void {
        localStorage.setItem('setupsToCompare', JSON.stringify(setups));
    }

    async loadTrackSVG(
        trackName: string,
        size: number = 512,
    ): Promise<TrackLayoutSVG> {
        const svgRes = await fetch(
            `assets/track-layouts/${trackName.toLowerCase()}.svg`,
        );

        const svgText = await svgRes.text();

        const doc = new DOMParser().parseFromString(svgText, 'image/svg+xml');

        const groupElement = doc.querySelector('g');
        const pathElement = doc.querySelector('path');

        const path: string = pathElement?.getAttribute('d') ?? '';
        const transform = groupElement?.getAttribute('transform') ?? '';

        return {
            path: this.normalizeSvgPath(path, transform, size),
            transform: '',
        };
    }

    normalizeSvgPath(path: string, transform: string, size: number): string {
        const sourceMatrix = this.getSvgTransformMatrix(transform);
        const segments = this.parseSvgPath(path, sourceMatrix);
        const points = segments.flatMap((segment) => segment.points);

        if (points.length === 0) {
            return '';
        }

        const minX = Math.min(...points.map((point) => point.x));
        const maxX = Math.max(...points.map((point) => point.x));
        const minY = Math.min(...points.map((point) => point.y));
        const maxY = Math.max(...points.map((point) => point.y));

        const width = maxX - minX;
        const height = maxY - minY;
        const scale = size / Math.max(width, height);

        const offsetX = (size - width * scale) / 2 - minX * scale;
        const offsetY = (size - height * scale) / 2 - minY * scale;

        return segments
            .map((segment) => {
                if (segment.command === 'Z') {
                    return 'Z';
                }

                const values = segment.points
                    .map((point) => [
                        this.formatSvgNumber(point.x * scale + offsetX),
                        this.formatSvgNumber(point.y * scale + offsetY),
                    ])
                    .flat()
                    .join(' ');

                return `${segment.command}${values}`;
            })
            .join(' ');
    }

    getSvgTransformMatrix(transform: string): DOMMatrix {
        const svgElement = document.createElementNS(
            'http://www.w3.org/2000/svg',
            'svg',
        );
        const groupElement = document.createElementNS(
            'http://www.w3.org/2000/svg',
            'g',
        );

        svgElement.appendChild(groupElement);
        groupElement.setAttribute('transform', transform);

        const matrix = groupElement.transform.baseVal.consolidate()?.matrix;

        if (!matrix) {
            return new DOMMatrix();
        }

        return new DOMMatrix([
            matrix.a,
            matrix.b,
            matrix.c,
            matrix.d,
            matrix.e,
            matrix.f,
        ]);
    }

    parseSvgPath(path: string, matrix: DOMMatrix): SvgPathSegment[] {
        const tokens =
            path.match(/[a-zA-Z]|[-+]?(?:\d*\.\d+|\d+\.?)(?:e[-+]?\d+)?/gi) ??
            [];

        const segments: SvgPathSegment[] = [];

        let index = 0;
        let command = '';

        let currentPoint: SvgPoint = { x: 0, y: 0 };
        let subpathStart: SvgPoint = { x: 0, y: 0 };

        const isCommand = (token: string): boolean => /^[a-zA-Z]$/.test(token);
        const readNumber = (): number => Number(tokens[index++]);

        while (index < tokens.length) {
            if (isCommand(tokens[index])) {
                command = tokens[index++];
            }

            switch (command) {
                case 'M':
                case 'm': {
                    let isFirstPoint = true;

                    while (index < tokens.length && !isCommand(tokens[index])) {
                        const point = {
                            x: readNumber(),
                            y: readNumber(),
                        };

                        currentPoint =
                            command === 'm'
                                ? {
                                      x: currentPoint.x + point.x,
                                      y: currentPoint.y + point.y,
                                  }
                                : point;

                        if (isFirstPoint) {
                            subpathStart = currentPoint;
                        }

                        segments.push({
                            command: isFirstPoint ? 'M' : 'L',
                            points: [this.transformPoint(currentPoint, matrix)],
                        });
                        isFirstPoint = false;
                    }
                    break;
                }
                case 'L':
                case 'l':
                    while (index < tokens.length && !isCommand(tokens[index])) {
                        const point = {
                            x: readNumber(),
                            y: readNumber(),
                        };

                        currentPoint =
                            command === 'l'
                                ? {
                                      x: currentPoint.x + point.x,
                                      y: currentPoint.y + point.y,
                                  }
                                : point;
                        segments.push({
                            command: 'L',
                            points: [this.transformPoint(currentPoint, matrix)],
                        });
                    }
                    break;
                case 'C':
                case 'c':
                    while (index < tokens.length && !isCommand(tokens[index])) {
                        const points = [
                            { x: readNumber(), y: readNumber() },
                            { x: readNumber(), y: readNumber() },
                            { x: readNumber(), y: readNumber() },
                        ];

                        const absolutePoints =
                            command === 'c'
                                ? points.map((point) => ({
                                      x: currentPoint.x + point.x,
                                      y: currentPoint.y + point.y,
                                  }))
                                : points;

                        currentPoint = absolutePoints[2];
                        segments.push({
                            command: 'C',
                            points: absolutePoints.map((point) =>
                                this.transformPoint(point, matrix),
                            ),
                        });
                    }
                    break;
                case 'Z':
                case 'z':
                    currentPoint = subpathStart;
                    segments.push({
                        command: 'Z',
                        points: [],
                    });
                    break;
                default:
                    index++;
                    break;
            }
        }

        return segments;
    }

    transformPoint(point: SvgPoint, matrix: DOMMatrix): SvgPoint {
        const transformedPoint = new DOMPoint(point.x, point.y).matrixTransform(
            matrix,
        );

        return {
            x: transformedPoint.x,
            y: transformedPoint.y,
        };
    }

    formatSvgNumber(value: number): string {
        return Number(value.toFixed(3)).toString();
    }
}
