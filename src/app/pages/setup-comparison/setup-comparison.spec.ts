import { Car } from '../../shared/interfaces/Car';
import { Game } from '../../shared/interfaces/Game';
import { Setup } from '../../shared/interfaces/Setup';
import { Track } from '../../shared/interfaces/Track';
import { DEFAULT_USER_SETTINGS } from '../../shared/interfaces/User';
import { Car as CarService } from '../../shared/services/car';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Setup as SetupService } from '../../shared/services/setup';
import { Track as TrackService } from '../../shared/services/track';
import { User } from '../../shared/services/user';
import { SetupComparison } from './setup-comparison';

describe('SetupComparison', () => {
    let commonService: jasmine.SpyObj<Common>;
    let gameService: jasmine.SpyObj<GameService>;
    let carService: jasmine.SpyObj<CarService>;
    let trackService: jasmine.SpyObj<TrackService>;
    let setupService: jasmine.SpyObj<SetupService>;
    let userService: jasmine.SpyObj<User>;

    const game: Game = {
        id: 'game-a',
        name: 'Game A',
        abbreviation: 'GA',
        is_auto_detected: false,
    };
    const car: Car = {
        id: 'car-a',
        name: 'Car A',
        class: 'GT3',
    };
    const track: Track = {
        id: 'track-a',
        name: 'Track A',
        abbreviation: 'TA',
        is_clockwise: true,
    };

    /**
     * Creates a new `Setup` object with the specified parameters.
     * @param id The ID of the setup.
     * @param conditions The track conditions for the setup (default is 'dry').
     * @returns A new `Setup` object with the specified ID and conditions.
     */
    function makeSetup(id: string, conditions = 'dry'): Setup {
        return {
            id,
            name: `Setup ${id}`,
            user_id: null,
            game_id: game.id,
            track_id: track.id,
            car_id: car.id,
            conditions,
            created_at: '2026-09-01',
            last_updated_at: '2026-09-01',
            is_synced: false,
            sync_excluded: false,
            sync_owner_id: null,
            server_is_public: null,
            source_path: '',
            values_hash: '',
            values: [],
        };
    }

    /**
     * Creates a new `SetupComparison` component instance.
     * @returns A `SetupComparison` component instance.
     */
    function createComponent(): SetupComparison {
        return new SetupComparison(
            commonService,
            gameService,
            carService,
            trackService,
            setupService,
            userService,
        );
    }

    beforeEach(() => {
        commonService = jasmine.createSpyObj<Common>('Common', [
            'getFavoriteSetups',
            'getSetupsToCompare',
            'setSetupsToCompare',
        ]);
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
        ]);
        carService = jasmine.createSpyObj<CarService>('Car', ['getAllCars']);
        trackService = jasmine.createSpyObj<TrackService>('Track', [
            'getAllTracks',
        ]);
        setupService = jasmine.createSpyObj<SetupService>('Setup', [
            'getAllSetups',
        ]);
        userService = jasmine.createSpyObj<User>('User', ['getSettings']);

        commonService.getFavoriteSetups.and.returnValue(['setup-a']);
        commonService.getSetupsToCompare.and.returnValue([
            makeSetup('setup-a'),
        ]);
        gameService.getAllGames.and.resolveTo([game]);
        carService.getAllCars.and.resolveTo([car]);
        trackService.getAllTracks.and.resolveTo([track]);
        setupService.getAllSetups.and.resolveTo([
            makeSetup('setup-a'),
            makeSetup('setup-b', 'wet'),
        ]);
        userService.getSettings.and.returnValue({
            ...DEFAULT_USER_SETTINGS,
            accent_color: 'purple',
        });
    });

    it('loads setup data and stored selections during initialization', async () => {
        const component = createComponent();

        await component.ngOnInit();

        expect(component.games).toEqual([game]);
        expect(component.cars).toEqual([car]);
        expect(component.tracks).toEqual([track]);
        expect(component.setups.length).toBe(2);
        expect(component.favoriteSetups).toEqual(['setup-a']);
        expect(component.setupsToCompare.map((item) => item.id)).toEqual([
            'setup-a',
        ]);
        expect(component.accentColor).toBe('purple');
    });

    it('toggles difference-only display', () => {
        const component = createComponent();

        component.toggleShowDifferencesOnly();
        expect(component.showDifferencesOnly).toBeTrue();

        component.toggleShowDifferencesOnly();
        expect(component.showDifferencesOnly).toBeFalse();
    });

    it('resolves setup-related names and fallbacks', () => {
        const component = createComponent();
        component.games = [game];
        component.cars = [car];
        component.tracks = [track];

        expect(component.getGameAbbreviationById(game.id)).toBe('GA');
        expect(component.getGameAbbreviationById('missing')).toBe('');
        expect(component.getTrackAbbreviationById(track.id)).toBe('TA');
        expect(component.getTrackAbbreviationById('missing')).toBe('');
        expect(component.getCarName(car.id)).toBe('Car A');
        expect(component.getCarName('missing')).toBe('');
    });

    it('persists comparison selections while the current list is within its limit', () => {
        const component = createComponent();
        const selected = [makeSetup('a'), makeSetup('b')];

        component.updateSetupsToCompare(selected);

        expect(component.setupsToCompare).toBe(selected);
        expect(commonService.setSetupsToCompare).toHaveBeenCalledWith(selected);

        component.setupsToCompare = [
            makeSetup('1'),
            makeSetup('2'),
            makeSetup('3'),
            makeSetup('4'),
        ];
        component.updateSetupsToCompare([makeSetup('replacement')]);

        expect(component.setupsToCompare.length).toBe(4);
        expect(commonService.setSetupsToCompare).toHaveBeenCalledTimes(1);
    });

    it('returns remaining setup objects and formatted selector options', () => {
        const component = createComponent();
        const compared = makeSetup('a');
        const remaining = makeSetup('b', 'wet');
        component.games = [game];
        component.tracks = [track];
        component.setups = [compared, remaining];
        component.setupsToCompare = [compared];

        expect(component.getRemainingSetupObjects()).toEqual([remaining]);
        expect(component.getRemainingSetupOptions()).toEqual([
            'Setup b - GA - TA - Wet',
        ]);
    });

    it('adds an existing selected setup and ignores an unknown id', () => {
        const component = createComponent();
        const first = makeSetup('a');
        const second = makeSetup('b');
        component.setups = [first, second];
        component.setupsToCompare = [first];
        spyOn(component, 'updateSetupsToCompare').and.callThrough();

        component.addSelectedSetup(second.id);
        expect(component.setupsToCompare).toEqual([first, second]);

        component.addSelectedSetup('missing');
        expect(component.updateSetupsToCompare).toHaveBeenCalledTimes(1);
    });
});
