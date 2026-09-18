import { TestBed } from '@angular/core/testing';
import { MatSnackBar } from '@angular/material/snack-bar';

import { Common } from './common';

describe('Common', () => {
    let service: Common;
    let snackBar: jasmine.SpyObj<MatSnackBar>;

    beforeEach(() => {
        snackBar = jasmine.createSpyObj<MatSnackBar>('MatSnackBar', ['open']);
        TestBed.configureTestingModule({
            providers: [{ provide: MatSnackBar, useValue: snackBar }],
        });
        service = TestBed.inject(Common);
        localStorage.removeItem('favoriteSetups');
        localStorage.removeItem('setupsToCompare');
    });

    afterEach(() => {
        localStorage.removeItem('favoriteSetups');
        localStorage.removeItem('setupsToCompare');
    });

    it('opens snack bars with default and custom presentation options', () => {
        service.openSnackBar('Saved');
        service.openSnackBar('Failed', 'error', 'Dismiss', 5000);

        expect(snackBar.open.calls.allArgs()).toEqual([
            [
                'Saved',
                'Close',
                {
                    duration: 3000,
                    verticalPosition: 'top',
                    horizontalPosition: 'center',
                    panelClass: 'snackbar-info',
                },
            ],
            [
                'Failed',
                'Dismiss',
                {
                    duration: 5000,
                    verticalPosition: 'top',
                    horizontalPosition: 'center',
                    panelClass: 'snackbar-error',
                },
            ],
        ]);
    });

    it('formats durations with either delimiter style', () => {
        expect(service.formatMsToHoursMinutesAndSeconds(0)).toBe('00:00:00');
        expect(service.formatMsToHoursMinutesAndSeconds(-1, false)).toBe(
            '0h 0m 0s',
        );
        expect(service.formatMsToHoursMinutesAndSeconds(3723000)).toBe(
            '01:02:03',
        );
        expect(service.formatMsToHoursMinutesAndSeconds(3723000, false)).toBe(
            '1h 2m 3s',
        );
    });

    it('formats lap times, including hidden zero-minute values', () => {
        expect(service.formatMillisecondsToLapTime(0)).toBe('');
        expect(service.formatMillisecondsToLapTime(83456.4)).toBe('1:23.456');
        expect(service.formatMillisecondsToLapTime(5432, true)).toBe('05.432');
        expect(service.formatMillisecondsToLapTime(65432, true)).toBe(
            '1:05.432',
        );
    });

    it('formats car identifiers as display names', () => {
        expect(service.formatCarIdToCarName('ferrari_296_gt3')).toBe(
            'ferrari 296 GT3',
        );
    });

    it('persists favorite setup identifiers with empty fallbacks', () => {
        expect(service.getFavoriteSetups()).toEqual([]);

        service.setFavoriteSetups(['setup-a', 'setup-b']);
        expect(service.getFavoriteSetups()).toEqual(['setup-a', 'setup-b']);

        localStorage.setItem('favoriteSetups', 'null');
        expect(service.getFavoriteSetups()).toEqual([]);
    });

    it('persists setups selected for comparison with empty fallbacks', () => {
        expect(service.getSetupsToCompare()).toEqual([]);

        const setups = [{ id: 'setup-a' }] as never[];
        service.setSetupsToCompare(setups);
        expect(service.getSetupsToCompare()).toEqual(setups);

        localStorage.setItem('setupsToCompare', 'null');
        expect(service.getSetupsToCompare()).toEqual([]);
    });

    it('loads and normalizes an SVG track path', async () => {
        spyOn(window, 'fetch').and.resolveTo(
            new Response(
                '<svg><g transform="translate(10 20)"><path d="M0 0 L10 0 L10 5 Z"/></g></svg>',
            ),
        );

        const result = await service.loadTrackSVG('SPA', 100);

        expect(window.fetch).toHaveBeenCalledWith(
            'assets/track-layouts/spa.svg',
        );
        expect(result.transform).toBe('');
        expect(result.path).toBe('M0 25 L100 25 L100 75 Z');
    });

    it('handles SVG documents without a group or path', async () => {
        spyOn(window, 'fetch').and.resolveTo(new Response('<svg></svg>'));

        await expectAsync(service.loadTrackSVG('missing')).toBeResolvedTo({
            path: '',
            transform: '',
        });
    });

    it('parses absolute and relative SVG path commands', () => {
        const segments = service.parseSvgPath(
            'M1 2 3 4 l1 1 L8 9 C1 2 3 4 5 6 c1 1 2 2 3 3 Z',
            new DOMMatrix(),
        );

        expect(segments.map((segment) => segment.command)).toEqual([
            'M',
            'L',
            'L',
            'L',
            'C',
            'C',
            'Z',
        ]);
        expect(segments[1].points[0]).toEqual({ x: 3, y: 4 });
        expect(segments[2].points[0]).toEqual({ x: 4, y: 5 });
        expect(segments[5].points[2]).toEqual({ x: 8, y: 9 });

        const relativeMove = service.parseSvgPath(
            'm1 2 3 4 z',
            new DOMMatrix(),
        );

        expect(relativeMove[1].points[0]).toEqual({ x: 4, y: 6 });
    });

    it('ignores unsupported SVG commands and empty paths', () => {
        expect(service.parseSvgPath('', new DOMMatrix())).toEqual([]);
        expect(service.parseSvgPath('Q 1 2 3 4', new DOMMatrix())).toEqual([]);
        expect(service.normalizeSvgPath('', '', 100)).toBe('');
    });

    it('transforms points and formats SVG numbers', () => {
        const matrix = new DOMMatrix([2, 0, 0, 3, 5, 7]);

        expect(service.transformPoint({ x: 2, y: 4 }, matrix)).toEqual({
            x: 9,
            y: 19,
        });
        expect(service.formatSvgNumber(1.23456)).toBe('1.235');
        expect(service.getSvgTransformMatrix('')).toEqual(new DOMMatrix());
    });
});
