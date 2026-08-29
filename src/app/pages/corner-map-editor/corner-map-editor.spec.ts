import { CornerMapEditor } from './corner-map-editor';
import { Common } from '../../shared/services/common';
import { Car } from '../../shared/services/car';
import { CornerMap } from '../../shared/services/corner-map';
import { Game } from '../../shared/services/game';
import { Session } from '../../shared/services/session';
import { Track } from '../../shared/services/track';
import { TrackLayout } from '../../shared/services/track-layout';
import { TrackMap } from '../../shared/services/track-map';

describe('CornerMapEditor', () => {
    function createEditor(): CornerMapEditor {
        return new CornerMapEditor(
            {} as Common,
            {} as Car,
            {} as CornerMap,
            {} as Game,
            {} as Session,
            {} as Track,
            {} as TrackLayout,
            {} as TrackMap,
        );
    }

    it('validates unique, ordered, non-overlapping corners', () => {
        const editor = createEditor();
        editor.corners = [
            { number: 1, name: 'Turn 1', start: 0.1, end: 0.2 },
            { number: 2, name: 'Turn 2', start: 0.3, end: 0.4 },
        ];

        expect(editor.getValidationErrors()).toEqual([]);

        editor.corners[1].number = 1;
        editor.corners[1].start = 0.15;

        expect(editor.getValidationErrors().join(' ')).toContain('duplicated');
        expect(editor.getValidationErrors().join(' ')).toContain('overlaps');
    });

    it('filters sessions to valid timed laps on the selected layout', () => {
        const editor = createEditor();
        editor.selectedTrackLayout = {
            id: 'layout-a',
            track_id: 'track',
            name: 'Main',
            length: 1,
            turns: 1,
        };

        editor.sessions = [
            {
                id: 'usable',
                layout_id: 'layout-a',
                laps: [{ is_valid: true, lap_time: 100 }],
            },
            {
                id: 'invalid',
                layout_id: 'layout-a',
                laps: [{ is_valid: false, lap_time: 100 }],
            },
            {
                id: 'other',
                layout_id: 'layout-b',
                laps: [{ is_valid: true, lap_time: 100 }],
            },
        ] as never;

        expect(editor.getCompatibleSessions().length).toBe(1);
        expect(editor.getCompatibleSessions().map((s) => s.id)).toEqual([
            'usable',
        ]);
    });
});
