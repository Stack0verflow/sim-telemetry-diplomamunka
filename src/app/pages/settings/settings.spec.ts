import { Game } from '../../shared/interfaces/Game';
import {
    DEFAULT_USER_SETTINGS,
    UserSettings,
} from '../../shared/interfaces/User';
import { Common } from '../../shared/services/common';
import { Game as GameService } from '../../shared/services/game';
import { Startup } from '../../shared/services/startup';
import { User } from '../../shared/services/user';
import { Settings } from './settings';

describe('Settings', () => {
    let commonService: jasmine.SpyObj<Common>;
    let gameService: jasmine.SpyObj<GameService>;
    let startupService: jasmine.SpyObj<Startup>;
    let userService: jasmine.SpyObj<User>;
    let initialSettings: UserSettings;

    const installedGame: Game = {
        id: 'installed',
        name: 'Installed Game',
        abbreviation: 'IG',
        location: 'C:/Games/Installed',
        is_auto_detected: true,
    };
    const manualGame: Game = {
        id: 'manual',
        name: 'Manual Game',
        abbreviation: 'MG',
        is_auto_detected: false,
    };

    /**
     * Creates a synthetic input event with the given value.
     * @param value The value to set on the input event.
     * @returns A synthetic input event with the given value.
     */
    function getInputEvent(value: string): Event {
        return { target: { value } } as unknown as Event;
    }

    /**
     * Creates a new `Settings` component instance.
     * @returns A `Settings` component instance.
     */
    function createComponent(): Settings {
        return new Settings(
            commonService,
            gameService,
            startupService,
            userService,
        );
    }

    beforeEach(() => {
        initialSettings = { ...DEFAULT_USER_SETTINGS };
        commonService = jasmine.createSpyObj<Common>('Common', [
            'openSnackBar',
        ]);
        gameService = jasmine.createSpyObj<GameService>('Game', [
            'getAllGames',
            'selectGameFolder',
            'updateGameLocation',
        ]);
        startupService = jasmine.createSpyObj<Startup>('Startup', [
            'setLaunchOnSystemStartup',
        ]);
        userService = jasmine.createSpyObj<User>('User', [
            'getSettings',
            'getGuestUsername',
            'getAllowedTrainingIntensities',
            'saveGuestUsername',
            'saveSettings',
        ]);

        gameService.getAllGames.and.resolveTo([installedGame, manualGame]);
        gameService.selectGameFolder.and.resolveTo(null);
        gameService.updateGameLocation.and.callFake((id, location) =>
            Promise.resolve({
                ...(id === installedGame.id ? installedGame : manualGame),
                location,
            }),
        );
        startupService.setLaunchOnSystemStartup.and.resolveTo();
        userService.getSettings.and.callFake(() => initialSettings);
        userService.getGuestUsername.and.returnValue('Guest Driver');
        userService.getAllowedTrainingIntensities.and.returnValue([
            'light',
            'medium',
            'intense',
            'dev',
        ]);
    });

    it('copies persisted user state into editable settings', () => {
        const component = createComponent();

        expect(component.settings).toEqual(initialSettings);
        expect(component.settings).not.toBe(initialSettings);
        expect(component.savedSettings).toEqual(initialSettings);
        expect(component.savedSettings).not.toBe(initialSettings);
        expect(component.guestUsername).toBe('Guest Driver');
        expect(component.trainingPlanIntensityOptions).toEqual([
            'light',
            'medium',
            'intense',
            'dev',
        ]);
        expect(component.developerToolsEnabled).toBeTrue();
    });

    it('starts loading on initialization and loads games', async () => {
        const component = createComponent();

        const load = spyOn(component, 'loadInitialData').and.resolveTo();

        component.ngOnInit();

        expect(load).toHaveBeenCalled();

        load.and.callThrough();
        await component.loadInitialData();

        expect(component.games).toEqual([installedGame, manualGame]);
    });

    it('separates installed and uninstalled games', () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        expect(component.getInstalledGames()).toEqual([installedGame]);
        expect(component.getNotInstalledGames()).toEqual([manualGame]);
        expect(component.getNotInstalledGameNames()).toEqual(['Manual Game']);
    });

    it('opens, updates and closes the manual game form', () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        component.openManualGameForm();
        component.selectManualGame('missing');

        expect(component.selectedManualGameId).toBeNull();

        component.selectManualGame(manualGame.id);
        component.updateManualGameLocation(getInputEvent(' D:/Games/Manual '));

        expect(component.showManualGameForm).toBeTrue();
        expect(component.selectedManualGameId).toBe(manualGame.id);
        expect(component.getSelectedManualGameName()).toBe('Manual Game');
        expect(component.canAddManualGame()).toBeTrue();

        component.closeManualGameForm();

        expect(component.showManualGameForm).toBeFalse();
        expect(component.selectedManualGameId).toBeNull();
        expect(component.manualGameLocation).toBe('');
        expect(component.getSelectedManualGameName()).toBeNull();
        expect(component.canAddManualGame()).toBeFalse();
    });

    it('updates and immediately persists the guest username', () => {
        const component = createComponent();

        component.updateGuestUsername(getInputEvent('New Driver'));

        expect(component.guestUsername).toBe('New Driver');
        expect(userService.saveGuestUsername).toHaveBeenCalledWith(
            'New Driver',
        );
    });

    it('selects and persists a new folder for an installed game', async () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        gameService.selectGameFolder.and.resolveTo('D:/Installed');
        spyOn(component, 'persistGameLocation').and.callThrough();

        await component.selectInstalledGameFolder(installedGame);

        expect(gameService.selectGameFolder).toHaveBeenCalledWith(
            installedGame.location,
        );
        expect(component.persistGameLocation).toHaveBeenCalledWith(
            installedGame.id,
            'D:/Installed',
        );
        expect(component.games[0].location).toBe('D:/Installed');
    });

    it('handles cancelled and failed installed game folder selection', async () => {
        const component = createComponent();

        spyOn(component, 'persistGameLocation').and.resolveTo(true);
        spyOn(component, 'showGameLocationError');

        await component.selectInstalledGameFolder(installedGame);
        expect(component.persistGameLocation).not.toHaveBeenCalled();

        gameService.selectGameFolder.and.rejectWith('Folder denied');
        await component.selectInstalledGameFolder(installedGame);

        expect(component.showGameLocationError).toHaveBeenCalledWith(
            'Folder denied',
        );
    });

    it('keeps the old installed location when persistence fails', async () => {
        const component = createComponent();
        const input = { value: 'D:/Invalid' };

        spyOn(component, 'persistGameLocation').and.resolveTo(false);

        await component.updateInstalledGameLocation(installedGame, {
            target: input,
        } as unknown as Event);

        expect(component.persistGameLocation).toHaveBeenCalledWith(
            installedGame.id,
            'D:/Invalid',
        );
        expect(input.value).toBe(installedGame.location!);

        component.persistGameLocation = jasmine
            .createSpy('persistGameLocation')
            .and.resolveTo(true);
        input.value = 'E:/Valid';
        await component.updateInstalledGameLocation(installedGame, {
            target: input,
        } as unknown as Event);

        expect(input.value).toBe('E:/Valid');
    });

    it('selects a manual folder using the current location as its default', async () => {
        const component = createComponent();
        component.manualGameLocation = 'C:/Current';

        gameService.selectGameFolder.and.resolveTo('D:/Selected');
        await component.selectManualGameFolder();

        expect(gameService.selectGameFolder).toHaveBeenCalledWith('C:/Current');
        expect(component.manualGameLocation).toBe('D:/Selected');

        component.manualGameLocation = '';
        gameService.selectGameFolder.and.resolveTo(null);
        await component.selectManualGameFolder();

        expect(gameService.selectGameFolder).toHaveBeenCalledWith(undefined);
        expect(component.manualGameLocation).toBe('');
    });

    it('reports manual folder selection errors', async () => {
        const component = createComponent();

        gameService.selectGameFolder.and.rejectWith(new Error('bad folder'));
        spyOn(component, 'showGameLocationError');

        await component.selectManualGameFolder();

        expect(component.showGameLocationError).toHaveBeenCalled();
    });

    it('adds a valid manual game and closes the form', async () => {
        const component = createComponent();
        component.games = [manualGame];

        component.openManualGameForm();
        component.selectedManualGameId = manualGame.id;
        component.manualGameLocation = 'D:/Manual';

        spyOn(component, 'persistGameLocation').and.resolveTo(true);
        spyOn(component, 'closeManualGameForm').and.callThrough();

        await component.addManualGame();

        expect(component.persistGameLocation).toHaveBeenCalledWith(
            manualGame.id,
            'D:/Manual',
        );
        expect(component.closeManualGameForm).toHaveBeenCalled();
        expect(component.showManualGameForm).toBeFalse();
    });

    it('does not add incomplete or unsuccessfully persisted manual games', async () => {
        const component = createComponent();

        const persist = spyOn(component, 'persistGameLocation').and.resolveTo(
            false,
        );
        spyOn(component, 'closeManualGameForm');

        await component.addManualGame();

        component.selectedManualGameId = manualGame.id;
        component.manualGameLocation = '   ';
        await component.addManualGame();

        expect(persist).not.toHaveBeenCalled();

        component.manualGameLocation = 'D:/Invalid';
        await component.addManualGame();

        expect(persist).toHaveBeenCalled();
        expect(component.closeManualGameForm).not.toHaveBeenCalled();
    });

    it('persists a game location and replaces only the updated game', async () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        const result = await component.persistGameLocation(
            manualGame.id,
            'D:/Manual',
        );

        expect(result).toBeTrue();
        expect(component.games[0]).toBe(installedGame);
        expect(component.games[1].location).toBe('D:/Manual');
    });

    it('reports persistence failures and preserves games', async () => {
        const component = createComponent();
        component.games = [installedGame, manualGame];

        gameService.updateGameLocation.and.rejectWith('Invalid executable');

        expect(
            await component.persistGameLocation(manualGame.id, 'bad'),
        ).toBeFalse();
        expect(component.games).toEqual([installedGame, manualGame]);
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Invalid executable',
            'error',
        );

        component.showGameLocationError(new Error('unknown'));
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'The selected game folder is not valid',
            'error',
        );
    });

    it('returns sampling-rate labels and the selected display text', () => {
        const component = createComponent();

        expect(component.getSamplingRateOptionTexts()).toBe(
            component.samplingRateOptionTexts,
        );
        expect(component.getDefaultSamplingRateText()).toBe('Medium (100 Hz)');

        component.samplingRateOptionTexts = [];
        expect(component.getDefaultSamplingRateText()).toBe('');
    });

    it('updates valid selector settings and rejects invalid values', () => {
        const component = createComponent();

        spyOn(component, 'updateSetting').and.callThrough();

        component.updateUnit('imperial');
        component.updateUnit('invalid');
        component.updateLanguage('english');
        component.updateLanguage('invalid');
        component.updateSamplingRate('High (200 Hz)');
        component.samplingRateOptions = [];
        component.updateSamplingRate('invalid');
        component.updateCoachingStyle('analytical');
        component.updateCoachingStyle('invalid');
        component.updateFeedbackDetail('detailed');
        component.updateFeedbackDetail('invalid');
        component.updateTrainingPlanIntensity('intense');
        component.updateTrainingPlanIntensity('invalid');
        component.updateSyncInterval('daily');
        component.updateSyncInterval('invalid');

        expect(component.settings.unit).toBe('imperial');
        expect(component.settings.default_sampling_rate).toBe('high');
        expect(component.settings.coaching_style).toBe('analytical');
        expect(component.settings.feedback_detail_level).toBe('detailed');
        expect(component.settings.training_plan_intensity).toBe('intense');
        expect(component.settings.sync_telemetry_interval).toBe('daily');
        expect(component.updateSetting).toHaveBeenCalledTimes(7);
        expect(component.hasUnsavedChanges).toBeTrue();
    });

    it('validates every selector value type', () => {
        const component = createComponent();

        expect(component.isUnit('metric')).toBeTrue();
        expect(component.isUnit('bad')).toBeFalse();
        expect(component.isLanguage('english')).toBeTrue();
        expect(component.isLanguage('bad')).toBeFalse();
        expect(component.isSamplingRate('low')).toBeTrue();
        expect(component.isSamplingRate('bad')).toBeFalse();
        expect(component.isCoachingStyle('balanced')).toBeTrue();
        expect(component.isCoachingStyle('bad')).toBeFalse();
        expect(component.isFeedbackDetail('brief')).toBeTrue();
        expect(component.isFeedbackDetail('bad')).toBeFalse();
        expect(component.isTrainingPlanIntensity('dev')).toBeTrue();
        expect(component.isTrainingPlanIntensity('bad')).toBeFalse();
        expect(component.isSyncInterval('hourly')).toBeTrue();
        expect(component.isSyncInterval('bad')).toBeFalse();
    });

    it('saves settings without changing the startup integration', async () => {
        const component = createComponent();

        component.updateSetting('theme', 'light');
        await component.saveSettings();

        expect(startupService.setLaunchOnSystemStartup).not.toHaveBeenCalled();
        expect(userService.saveSettings).toHaveBeenCalledWith(
            component.settings,
        );
        expect(component.savedSettings).toEqual(component.settings);
        expect(component.savedSettings).not.toBe(component.settings);
        expect(component.hasUnsavedChanges).toBeFalse();
    });

    it('updates startup integration before saving a changed preference', async () => {
        const component = createComponent();

        component.updateSetting('launch_on_system_startup', true);
        await component.saveSettings();

        expect(startupService.setLaunchOnSystemStartup).toHaveBeenCalledWith(
            true,
        );
        expect(userService.saveSettings).toHaveBeenCalled();
    });

    it('does not save when startup integration rejects the change', async () => {
        const component = createComponent();

        component.updateSetting('launch_on_system_startup', true);
        startupService.setLaunchOnSystemStartup.and.rejectWith(
            'Startup denied',
        );
        await component.saveSettings();

        expect(userService.saveSettings).not.toHaveBeenCalled();
        expect(component.hasUnsavedChanges).toBeTrue();
        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Startup denied',
            'error',
        );

        startupService.setLaunchOnSystemStartup.and.rejectWith(
            new Error('unknown'),
        );
        await component.saveSettings();

        expect(commonService.openSnackBar).toHaveBeenCalledWith(
            'Failed to update launch on system startup setting',
            'error',
        );
    });

    it('detects when settings match or differ from the saved snapshot', () => {
        const component = createComponent();

        component.checkForUnsavedChanges();
        expect(component.hasUnsavedChanges).toBeFalse();

        component.settings.font_size += 1;
        component.checkForUnsavedChanges();
        expect(component.hasUnsavedChanges).toBeTrue();

        component.settings.font_size = component.savedSettings.font_size;
        component.checkForUnsavedChanges();
        expect(component.hasUnsavedChanges).toBeFalse();
    });
});
