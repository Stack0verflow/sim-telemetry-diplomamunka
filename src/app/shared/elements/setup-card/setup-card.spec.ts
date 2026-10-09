import { SetupCard } from './setup-card';
import { Setup } from '../../interfaces/Setup';

describe('SetupCard', () => {
    /**
     * Creates a new `Setup` object with the specified parameters.
     * @param id The ID of the setup.
     * @param value The value for the setup's tyre pressure.
     * @returns A new `Setup` object.
     */
    function makeSetup(id: string, value = 1): Setup {
        return {
            id,
            name: `Setup ${id}`,
            user_id: null,
            game_id: 'game-a',
            track_id: 'track-a',
            car_id: 'car-a',
            conditions: 'dry',
            created_at: '2026-09-01',
            last_updated_at: '2026-09-01',
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            source_path: '',
            values_hash: '',
            values: [
                { category: 'Tyres', key: 'pressure', value },
                { category: 'Alignment', key: 'camber', value: -3.5 },
            ],
        };
    }

    /**
     * Creates a new `SetupCard` component instance.
     * @returns A new `SetupCard` component instance.
     */
    function createComponent(): SetupCard {
        const component = new SetupCard();
        component.setup = makeSetup('a');
        component.favoriteSetups = [];
        component.setupsToCompare = [];

        return component;
    }

    it('emits close and delete actions', () => {
        const component = createComponent();

        const close = spyOn(component.close, 'emit');
        const deleteSetup = spyOn(component.delete, 'emit');

        component.closeCard();
        component.deleteSetup();

        expect(close).toHaveBeenCalled();
        expect(deleteSetup).toHaveBeenCalled();
    });

    it('groups setup values by category', () => {
        const component = createComponent();
        component.setup.values.push({
            category: 'Tyres',
            key: 'toe',
            value: 0.1,
        });

        const groups = component.getGroupedValues();

        expect(groups.map((group) => group.category)).toEqual([
            'Tyres',
            'Alignment',
        ]);
        expect(groups[0].items.length).toBe(2);
        expect(groups[1].items.length).toBe(1);
    });

    it('reports favorite and comparison selection state', () => {
        const component = createComponent();

        expect(component.isSetupFavorite()).toBeFalse();
        expect(component.isSetupSelectedToCompare()).toBeFalse();

        component.favoriteSetups = [component.setup.id];
        component.setupsToCompare = [component.setup];

        expect(component.isSetupFavorite()).toBeTrue();
        expect(component.isSetupSelectedToCompare()).toBeTrue();
    });

    it('emits a cloud action without changing synchronization state', () => {
        const component = createComponent();
        const emit = spyOn(component.cloudAction, 'emit');

        component.requestCloudAction();

        expect(component.setup.is_synced).toBeFalse();
        expect(emit).toHaveBeenCalledOnceWith(component.setup);
    });

    it('does not emit a cloud action while one is pending', () => {
        const component = createComponent();
        component.cloudActionPending = true;
        const emit = spyOn(component.cloudAction, 'emit');

        component.requestCloudAction();

        expect(emit).not.toHaveBeenCalled();
    });

    it('adds and removes the setup from favorites', () => {
        const component = createComponent();

        const emit = spyOn(component.updateFavoriteSetups, 'emit');

        component.toggleFavoriteStatus();
        expect(component.favoriteSetups).toEqual(['a']);
        expect(emit).toHaveBeenCalledWith(['a']);

        component.toggleFavoriteStatus();
        expect(component.favoriteSetups).toEqual([]);
        expect(emit).toHaveBeenCalledWith([]);
    });

    it('adds and removes the setup from comparison', () => {
        const component = createComponent();

        const emit = spyOn(component.updateCompareStatus, 'emit');

        component.toggleCompareStatus();
        expect(component.setupsToCompare).toEqual([component.setup]);
        expect(emit).toHaveBeenCalledWith([component.setup]);

        component.toggleCompareStatus();
        expect(component.setupsToCompare).toEqual([]);
        expect(emit).toHaveBeenCalledWith([]);
    });

    it('emits an oversized comparison without changing a full selection', () => {
        const component = createComponent();
        const existing = [makeSetup('b'), makeSetup('c'), makeSetup('d')];
        component.setupsToCompare = existing;

        const emit = spyOn(component.updateCompareStatus, 'emit');

        component.toggleCompareStatus();

        expect(component.setupsToCompare).toBe(existing);
        expect(emit).toHaveBeenCalledWith([component.setup, ...existing]);
    });

    it('detects differing comparison values only when enabled', () => {
        const component = createComponent();
        component.setupsToCompare = [makeSetup('a', 1), makeSetup('b', 2)];

        expect(component.isValueDifferent('pressure')).toBeFalse();

        component.showDifferences = true;
        expect(component.isValueDifferent('pressure')).toBeTrue();
        expect(component.isValueDifferent('camber')).toBeFalse();
    });

    it('rounds finite values and preserves non-finite values', () => {
        const component = createComponent();

        expect(component.getRoundedValue(1.236)).toBe(1.24);
        expect(component.getRoundedValue(Number.POSITIVE_INFINITY)).toBe(
            Number.POSITIVE_INFINITY,
        );
    });
});
