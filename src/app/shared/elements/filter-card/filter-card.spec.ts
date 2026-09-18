import { FilterCard } from './filter-card';

describe('FilterCard', () => {
    it('emits every updated filter value', () => {
        const component = new FilterCard();

        const game = spyOn(component.selectedGame, 'emit');
        const track = spyOn(component.selectedTrack, 'emit');
        const car = spyOn(component.selectedCar, 'emit');
        const conditions = spyOn(component.selectedConditions, 'emit');

        component.updateSelectedGame('Game A');
        component.updateSelectedTrack('Track A');
        component.updateSelectedCar('Car A');
        component.updateSelectedConditions('wet');

        expect(game).toHaveBeenCalledWith('Game A');
        expect(track).toHaveBeenCalledWith('Track A');
        expect(car).toHaveBeenCalledWith('Car A');
        expect(conditions).toHaveBeenCalledWith('wet');
    });
});
