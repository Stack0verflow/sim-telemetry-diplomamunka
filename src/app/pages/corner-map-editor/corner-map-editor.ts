import {
    Component,
    ElementRef,
    HostListener,
    OnInit,
    ViewChild,
} from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatCheckboxModule } from '@angular/material/checkbox';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressSpinnerModule } from '@angular/material/progress-spinner';
import { Card } from '../../shared/elements/card/card';
import { Selector } from '../../shared/elements/selector/selector';
import {
    AggregatedCornerMapTelemetry,
    CornerDefinition,
    CornerMapRecord,
    DragBoundary,
    EditableCornerDefinition,
    TrackMapMarker,
    TrackMapValueSegment,
} from '../../shared/interfaces/CornerMap';
import { Game } from '../../shared/interfaces/Game';
import { Car } from '../../shared/interfaces/Car';
import { Lap } from '../../shared/interfaces/Lap';
import { Session } from '../../shared/interfaces/Session';
import { Track } from '../../shared/interfaces/Track';
import { TrackLayout } from '../../shared/interfaces/TrackLayout';
import { TrackLayoutSVG } from '../../shared/interfaces/TrackLayoutSVG';
import { CleanedTelemetry } from '../../shared/interfaces/Telemetry';
import { Common } from '../../shared/services/common';
import { Car as CarService } from '../../shared/services/car';
import { CornerMap } from '../../shared/services/corner-map';
import { Game as GameService } from '../../shared/services/game';
import { Session as SessionService } from '../../shared/services/session';
import { Track as TrackService } from '../../shared/services/track';
import { TrackLayout as TrackLayoutService } from '../../shared/services/track-layout';
import { TrackMap } from '../../shared/services/track-map';

@Component({
    selector: 'app-corner-map-editor',
    imports: [
        Card,
        Selector,
        MatButtonModule,
        MatCheckboxModule,
        MatIconModule,
        MatProgressSpinnerModule,
    ],
    templateUrl: './corner-map-editor.html',
    styleUrl: './corner-map-editor.scss',
})
export class CornerMapEditor implements OnInit {
    @ViewChild('trackPath') trackPath?: ElementRef<SVGPathElement>;
    @ViewChild('trackSvg') trackSvg?: ElementRef<SVGSVGElement>;

    trackLayoutSVG: TrackLayoutSVG = { path: '', transform: '' };
    trackLayoutOffset: number = 0;
    isTrackClockwise: boolean = true;

    games: Game[] = [];
    cars: Car[] = [];
    tracks: Track[] = [];
    trackLayouts: TrackLayout[] = [];
    sessions: Session[] = [];

    cornerMapRecord: CornerMapRecord = {};
    selectedTrackLayout: TrackLayout | null = null;
    selectedSessionIds = new Set<string>();
    corners: EditableCornerDefinition[] = [];
    selectedCornerIndex: number = -1;

    loading: boolean = true;
    loadingTelemetry: boolean = false;
    loadError: string = '';
    telemetryError: string = '';
    hasUnsavedChanges: boolean = false;
    aggregatedTelemetry: AggregatedCornerMapTelemetry = this.emptyAggregation();

    showSpeed: boolean = false;
    showBrake: boolean = true;
    showThrottle: boolean = true;
    showMarkers: boolean = true;
    showCorners: boolean = true;

    dragState: { index: number; boundary: DragBoundary } | null = null;

    PATH_SEARCH_STEPS = 600;

    constructor(
        private commonService: Common,
        private carService: CarService,
        private cornerMapService: CornerMap,
        private gameService: GameService,
        private sessionService: SessionService,
        private trackService: TrackService,
        private trackLayoutService: TrackLayoutService,
        private trackMapService: TrackMap,
    ) {}

    async ngOnInit(): Promise<void> {
        try {
            await this.loadInitialData();
        } catch (error) {
            this.loadError = this.createErrorMessage(
                error,
                'Failed to load editor data',
            );
        } finally {
            this.loading = false;
        }
    }

    async loadInitialData(): Promise<void> {
        [
            this.games,
            this.cars,
            this.tracks,
            this.trackLayouts,
            this.sessions,
            this.cornerMapRecord,
        ] = await Promise.all([
            this.gameService.getAllGames(),
            this.carService.getAllCars(),
            this.trackService.getAllTracks(),
            this.trackLayoutService.getAllTrackLayouts(),
            this.sessionService.getAllSessions(),
            this.cornerMapService.loadRecord(),
        ]);

        this.sessions.sort((a, b) => (a.ended_at < b.ended_at ? 1 : -1));
    }

    @HostListener('window:beforeunload', ['$event'])
    warnBeforeUnload(event: BeforeUnloadEvent): void {
        if (this.hasUnsavedChanges) {
            event.preventDefault();
        }
    }

    canDeactivate(): boolean {
        return (
            !this.hasUnsavedChanges ||
            window.confirm('Discard the unsaved corner map changes?')
        );
    }

    getLayoutNames(): string[] {
        return this.trackLayouts.map((l) => {
            const track = this.tracks.find((item) => item.id === l.track_id);
            return `${track?.name ?? 'Unknown track'} — ${l.name}`;
        });
    }

    getSelectedLayoutName(): string | null {
        if (!this.selectedTrackLayout) {
            return null;
        }

        const layoutIndex = this.trackLayouts.findIndex(
            (l) => l.id === this.selectedTrackLayout!.id,
        );

        return this.getLayoutNames()[layoutIndex] ?? null;
    }

    getCompatibleSessions(): Session[] {
        if (!this.selectedTrackLayout) {
            return [];
        }

        return this.sessions.filter(
            (s) =>
                s.layout_id === this.selectedTrackLayout!.id &&
                s.laps.some((lap) => lap.is_valid && lap.lap_time > 0),
        );
    }

    getSelectedSessions(): Session[] {
        return this.getCompatibleSessions().filter((s) =>
            this.selectedSessionIds.has(s.id),
        );
    }

    getMixedSelectionWarning(): string {
        const selectedSessions = this.getSelectedSessions();

        if (selectedSessions.length < 2) {
            return '';
        }

        const cars = new Set(selectedSessions.map((s) => s.car_id));
        const conditions = new Set(selectedSessions.map((s) => s.conditions));

        if (cars.size > 1 && conditions.size > 1) {
            return 'Selected sessions use different cars and conditions. Averaged input points may be less representative.';
        }
        if (cars.size > 1) {
            return 'Selected sessions use different cars. Averaged input points may be less representative.';
        }
        if (conditions.size > 1) {
            return 'Selected sessions use different conditions. Averaged input points may be less representative.';
        }

        return '';
    }

    async selectLayout(layoutId: string): Promise<void> {
        const layout = this.trackLayouts.find((l) => l.id === layoutId) ?? null;

        if (!layout || layout.id === this.selectedTrackLayout?.id) {
            return;
        }

        if (!this.confirmDiscard()) {
            return;
        }

        this.selectedTrackLayout = layout;
        this.corners = (this.cornerMapRecord[layout.id] ?? []).map(
            (corner) => ({
                ...corner,
            }),
        );
        this.selectedCornerIndex = this.corners.length ? 0 : -1;

        this.hasUnsavedChanges = false;
        this.selectedSessionIds.clear();
        this.aggregatedTelemetry = this.emptyAggregation();
        this.telemetryError = '';

        await this.loadTrackLayout();

        const newestSession = this.getCompatibleSessions()[0];

        if (newestSession) {
            this.selectedSessionIds.add(newestSession.id);
            await this.loadSelectedTelemetry();
        }
    }

    async toggleSession(session: Session, checked: boolean): Promise<void> {
        if (checked) {
            this.selectedSessionIds.add(session.id);
        } else {
            this.selectedSessionIds.delete(session.id);
        }

        await this.loadSelectedTelemetry();
    }

    async loadSelectedTelemetry(): Promise<void> {
        this.telemetryError = '';
        this.aggregatedTelemetry = this.emptyAggregation();

        const availablelaps = this.getSelectedSessions().flatMap((s) =>
            s.laps.filter((l) => l.is_valid && l.lap_time > 0),
        );

        if (availablelaps.length <= 0) {
            return;
        }

        this.loadingTelemetry = true;
        try {
            const loadedLapData = await Promise.allSettled(
                availablelaps.map(async (lap) => ({
                    lap,
                    telemetry: await this.sessionService.loadLapTelemetry(
                        lap.id,
                    ),
                })),
            );

            const loadedLapInputs = loadedLapData
                .filter(
                    (
                        result,
                    ): result is PromiseFulfilledResult<{
                        lap: Lap;
                        telemetry: CleanedTelemetry[];
                    }> => result.status === 'fulfilled',
                )
                .map((result) => result.value);

            this.aggregatedTelemetry =
                this.cornerMapService.aggregate(loadedLapInputs);

            const failedCount = loadedLapData.length - loadedLapInputs.length;
            if (!this.aggregatedTelemetry.loadedLapCount) {
                this.telemetryError =
                    'No complete timed lap telemetry was available for the selected sessions.';
            } else if (failedCount > 0) {
                this.telemetryError = `${failedCount} lap telemetry file${failedCount === 1 ? '' : 's'} could not be loaded and were ignored.`;
            }
        } catch (error) {
            this.telemetryError = this.createErrorMessage(
                error,
                'Failed to load lap telemetry',
            );
        } finally {
            this.loadingTelemetry = false;
        }
    }

    // replaces the current corners with the suggestions generated from the aggregated telemetry
    useSuggestions(): void {
        if (this.aggregatedTelemetry.suggestions.length <= 0) {
            return;
        }

        if (
            this.corners.length > 0 &&
            !window.confirm(
                'Replace the current corners with the generated suggestions?',
            )
        ) {
            return;
        }

        this.corners = this.aggregatedTelemetry.suggestions.map((corner) => ({
            ...corner,
        }));
        this.selectedCornerIndex = 0;
        this.markDirty();
    }

    // adds a new corner after the last corner, or at the start if there are no corners
    addCorner(): void {
        const previous = this.corners[this.corners.length - 1];
        const start = previous ? Math.min(previous.end + 0.01, 0.98) : 0;

        this.corners.push({
            number: this.getNextCornerNumber(),
            name: `Turn ${this.getNextCornerNumber()}`,
            start,
            end: Math.min(start + 0.02, 1),
            needsReview: true,
        });

        this.selectedCornerIndex = this.corners.length - 1;
        this.markDirty();
    }

    // removes the corner at the specified index
    deleteCorner(index: number): void {
        this.corners.splice(index, 1);
        this.selectedCornerIndex = Math.min(index, this.corners.length - 1);
        this.markDirty();
    }

    // swaps the corner at the specified index with the next or previous corner,
    // depending on the direction
    moveCorner(index: number, direction: -1 | 1): void {
        const target = index + direction;

        if (target < 0 || target >= this.corners.length) {
            return;
        }

        [this.corners[index], this.corners[target]] = [
            this.corners[target],
            this.corners[index],
        ];
        this.selectedCornerIndex = target;
        this.markDirty();
    }

    // renumbers the corners sequentially and updates their names
    renumberCorners(): void {
        this.corners.forEach((corner, index) => {
            corner.number = index + 1;
            if (/^Turn \d+$/.test(corner.name)) {
                corner.name = `Turn ${index + 1}`;
            }
        });
        this.markDirty();
    }

    // updates a specific field of a corner at the given index
    updateCorner(
        index: number,
        field: keyof CornerDefinition,
        value: string,
    ): void {
        const corner = this.corners[index];

        if (field === 'name') {
            corner.name = value;
        } else {
            corner[field] = Number(value);
        }

        corner.needsReview = false;
        this.markDirty();
    }

    // resets the corners to the saved state for the selected layout,
    // discarding unsaved changes
    resetLayout(): void {
        if (!this.selectedTrackLayout || !this.confirmDiscard()) {
            return;
        }

        this.corners = (
            this.cornerMapRecord[this.selectedTrackLayout.id] ?? []
        ).map((corner) => ({ ...corner }));

        this.selectedCornerIndex = this.corners.length ? 0 : -1;
        this.hasUnsavedChanges = false;
    }

    async importRecord(): Promise<void> {
        if (!this.confirmDiscard()) {
            return;
        }

        try {
            const importedRecord = await this.cornerMapService.importRecord();
            if (!importedRecord) {
                return;
            }

            this.cornerMapRecord = importedRecord;
            if (this.selectedTrackLayout) {
                this.corners = (
                    importedRecord[this.selectedTrackLayout.id] ?? []
                ).map((corner) => ({ ...corner }));

                this.selectedCornerIndex = this.corners.length ? 0 : -1;
            }

            this.hasUnsavedChanges = false;
            this.commonService.openSnackBar(
                'Corner map record imported',
                'success',
            );
        } catch (error) {
            this.commonService.openSnackBar(
                this.createErrorMessage(error, 'Failed to import record'),
                'error',
            );
        }
    }

    async exportRecord(): Promise<void> {
        if (!this.selectedTrackLayout || this.getValidationErrors().length) {
            return;
        }

        // create a new record with the updated corners for the selected layout
        const record: CornerMapRecord = {
            ...this.cornerMapRecord,
            [this.selectedTrackLayout.id]: this.corners.map(
                ({ number, name, start, end }) => ({
                    number,
                    name: name.trim(),
                    start,
                    end,
                }),
            ),
        };

        try {
            const path = await this.cornerMapService.exportRecord(record);

            if (!path) {
                return;
            }

            this.cornerMapRecord = record;
            this.hasUnsavedChanges = false;
            this.commonService.openSnackBar(
                `Record exported to ${path}`,
                'success',
            );
        } catch (error) {
            this.commonService.openSnackBar(
                this.createErrorMessage(error, 'Failed to export record'),
                'error',
            );
        }
    }

    // validates the corners and returns an array of error messages for any issues found
    getValidationErrors(): string[] {
        const errors: string[] = [];
        const numbers = new Set<number>();

        this.corners.forEach((corner, index) => {
            const label = `Row ${index + 1}`;

            if (!Number.isInteger(corner.number) || corner.number <= 0) {
                errors.push(`${label}: number must be a positive integer`);
            } else if (numbers.has(corner.number)) {
                errors.push(
                    `${label}: corner number ${corner.number} is duplicated`,
                );
            }

            numbers.add(corner.number);

            if (!corner.name.trim()) {
                errors.push(`${label}: name is required`);
            }

            if (
                !Number.isFinite(corner.start) ||
                !Number.isFinite(corner.end) ||
                corner.start < 0 ||
                corner.end > 1 ||
                corner.start >= corner.end
            ) {
                errors.push(
                    `${label}: boundaries must satisfy 0 ≤ start < end ≤ 1`,
                );
            }

            if (index > 0 && corner.start < this.corners[index - 1].end) {
                errors.push(`${label}: region overlaps the previous row`);
            }
        });

        return errors;
    }

    // returns a string label for a session, including its date, game, car, and conditions
    getSessionLabelText(session: Session): string {
        const game = this.games.find((g) => g.id === session.game_id);
        const car = this.cars.find((c) => c.id === session.car_id);

        return `${new Date(session.ended_at).toLocaleString()} - ${game?.abbreviation ?? 'Unknown'} - ${car?.name ?? session.car_id} - ${session.conditions}`;
    }

    // calculates and returns a color based on the speed value of a segment,
    // mapping it to a hue between red and green
    getSpeedColor(segment: TrackMapValueSegment): string {
        const speeds = this.aggregatedTelemetry.speedSegments.map(
            (s) => s.value,
        );

        const minimum = Math.min(...speeds);
        const maximum = Math.max(...speeds);
        const ratio =
            maximum > minimum
                ? (segment.value - minimum) / (maximum - minimum)
                : 0.5;

        return `hsl(${Math.round(ratio * 120)}, 85%, 50%)`;
    }

    getSegmentDashArray(segment: { start: number; end: number }): string {
        return this.trackMapService.getSegmentDashArray(
            this.trackPath?.nativeElement,
            segment,
        );
    }

    getSegmentDashOffset(segment: { start: number; end: number }): number {
        return this.trackMapService.getSegmentDashOffset(
            this.trackPath?.nativeElement,
            segment,
            this.isTrackClockwise,
            this.trackLayoutOffset,
        );
    }

    markerPoint(marker: TrackMapMarker): { x: number; y: number } {
        return this.pointAt(marker.position);
    }

    cornerPoint(
        index: number,
        boundary: DragBoundary,
    ): { x: number; y: number } {
        const corner = this.corners[index];
        return this.pointAt(corner?.[boundary] ?? 0);
    }

    beginDrag(
        event: PointerEvent,
        index: number,
        boundary: DragBoundary,
    ): void {
        event.preventDefault();
        this.selectedCornerIndex = index;
        this.dragState = { index, boundary };
        (event.currentTarget as Element).setPointerCapture(event.pointerId);
    }

    endDrag(): void {
        this.dragState = null;
    }

    // updates the position of the corner boundary being dragged based on the mouse position
    dragBoundary(event: PointerEvent): void {
        if (!this.dragState || !this.trackPath || !this.trackSvg) {
            return;
        }

        const svg = this.trackSvg.nativeElement;
        const matrix = svg.getScreenCTM();

        if (!matrix) {
            return;
        }

        const svgPoint = svg.createSVGPoint();
        svgPoint.x = event.clientX;
        svgPoint.y = event.clientY;
        const localPoint = svgPoint.matrixTransform(matrix.inverse());
        const path = this.trackPath.nativeElement;
        const length = path.getTotalLength();
        let nearestLength = 0;
        let nearestDistance = Number.POSITIVE_INFINITY;

        // search along the path to find the point closest to the mouse position,
        // using a fixed number of steps for efficiency
        for (let index = 0; index <= this.PATH_SEARCH_STEPS; index++) {
            const candidateLength = (index / this.PATH_SEARCH_STEPS) * length;
            const point = path.getPointAtLength(candidateLength);
            const distance = Math.hypot(
                point.x - localPoint.x,
                point.y - localPoint.y,
            );

            if (distance < nearestDistance) {
                nearestDistance = distance;
                nearestLength = candidateLength;
            }
        }

        // convert the nearest length along the path to a normalized position (0 to 1)
        const position = this.trackMapService.getTelemetryPosition(
            nearestLength / length,
            this.isTrackClockwise,
            this.trackLayoutOffset,
        );

        // update the corner boundary being dragged with the new position,
        // rounded to 4 decimal places
        this.corners[this.dragState.index][this.dragState.boundary] = Number(
            position.toFixed(4),
        );
        this.corners[this.dragState.index].needsReview = false;
        this.markDirty();
    }

    // loads the SVG path and transform for the selected track layout,
    // and sets the layout offset and clockwise direction
    async loadTrackLayout(): Promise<void> {
        const track = this.tracks.find(
            (t) => t.id === this.selectedTrackLayout?.track_id,
        );

        if (!track) {
            this.trackLayoutSVG = { path: '', transform: '' };
            return;
        }

        // convert the track abbreviation to lowercase and replace spaces with underscores
        const trackName = track.abbreviation
            .trim()
            .toLowerCase()
            .replace(/\s+/g, '_');
        this.isTrackClockwise = track.is_clockwise;
        this.trackLayoutOffset =
            this.trackMapService.getLayoutOffset(trackName);

        try {
            this.trackLayoutSVG = await this.commonService.loadTrackSVG(
                trackName,
                512,
            );
        } catch {
            this.trackLayoutSVG = { path: '', transform: '' };
            this.telemetryError = `No SVG track map is available for ${track.name}.`;
        }
    }

    // returns the x and y coordinates of a point on the track path corresponding to a
    // normalized position (0 to 1)
    pointAt(position: number): { x: number; y: number } {
        if (!this.trackPath) {
            return { x: 0, y: 0 };
        }

        return this.trackMapService.getPoint(
            this.trackPath.nativeElement,
            position,
            this.isTrackClockwise,
            this.trackLayoutOffset,
        );
    }

    // returns the next available corner number, which is one greater than the highest existing corner number
    getNextCornerNumber(): number {
        return Math.max(0, ...this.corners.map((c) => c.number)) + 1;
    }

    confirmDiscard(): boolean {
        return (
            !this.hasUnsavedChanges ||
            window.confirm('Discard the unsaved corner map changes?')
        );
    }

    markDirty(): void {
        this.hasUnsavedChanges = true;
    }

    createErrorMessage(error: unknown, fallback: string): string {
        return typeof error === 'string' ? error : fallback;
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
