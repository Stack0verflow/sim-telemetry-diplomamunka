import { ActivatedRoute, Router } from '@angular/router';
import { SessionAnalysis } from './session-analysis';
import { Common } from '../../shared/services/common';
import { Game } from '../../shared/services/game';
import { Car } from '../../shared/services/car';
import { Track } from '../../shared/services/track';
import { TrackLayout } from '../../shared/services/track-layout';
import { Session } from '../../shared/services/session';
import { User } from '../../shared/services/user';
import {
    DEFAULT_USER_SETTINGS,
    UserSettings,
} from '../../shared/interfaces/User';

describe('SessionAnalysis', () => {
    function createComponent(showConfidence: boolean): SessionAnalysis {
        const settings: UserSettings = {
            ...DEFAULT_USER_SETTINGS,
            show_confidence_on_analysis: showConfidence,
        };
        const userService = {
            getSettings: () => settings,
        } as User;

        return new SessionAnalysis(
            {} as ActivatedRoute,
            {} as Router,
            {} as Common,
            {} as Game,
            {} as Car,
            {} as Track,
            {} as TrackLayout,
            {} as Session,
            userService,
        );
    }

    it('shows confidence by default when enabled in user settings', () => {
        const component = createComponent(true);

        expect(component.showConfidenceByDefault).toBeTrue();
        expect(component.isConfidenceVisible('metric:0')).toBeTrue();
    });

    it('hides confidence by default when disabled in user settings', () => {
        const component = createComponent(false);

        expect(component.showConfidenceByDefault).toBeFalse();
        expect(component.isConfidenceVisible('metric:0')).toBeFalse();
    });

    it('reveals only the hovered or focused confidence', () => {
        const component = createComponent(false);

        component.setConfidenceHovered('metric:0', true);
        expect(component.isConfidenceVisible('metric:0')).toBeTrue();
        expect(component.isConfidenceVisible('metric:1')).toBeFalse();

        component.setConfidenceHovered('metric:0', false);
        expect(component.isConfidenceVisible('metric:0')).toBeFalse();

        component.setConfidenceFocused('feedback:strength:0', true);
        expect(component.isConfidenceVisible('feedback:strength:0')).toBeTrue();
        expect(
            component.isConfidenceVisible('feedback:weakness:0'),
        ).toBeFalse();

        component.setConfidenceFocused('feedback:strength:0', false);
        expect(
            component.isConfidenceVisible('feedback:strength:0'),
        ).toBeFalse();
    });

    it('keeps a confidence visible while either hover or focus is active', () => {
        const component = createComponent(false);
        const key = 'metric:0';

        component.setConfidenceHovered(key, true);
        component.setConfidenceFocused(key, true);
        component.setConfidenceHovered(key, false);

        expect(component.isConfidenceVisible(key)).toBeTrue();

        component.setConfidenceFocused(key, false);
        expect(component.isConfidenceVisible(key)).toBeFalse();
    });

    it('keeps a pinned confidence visible until it is clicked again', () => {
        const component = createComponent(false);
        const key = 'feedback:tip:0';

        component.setConfidenceHovered(key, true);
        component.toggleConfidencePinned(key);
        component.setConfidenceHovered(key, false);

        expect(component.isConfidenceVisible(key)).toBeTrue();
        expect(component.pinnedConfidenceKeys.has(key)).toBeTrue();

        component.setConfidenceHovered(key, true);
        component.setConfidenceFocused(key, true);
        component.toggleConfidencePinned(key);

        expect(component.isConfidenceVisible(key)).toBeFalse();
        expect(component.pinnedConfidenceKeys.has(key)).toBeFalse();
    });
});
