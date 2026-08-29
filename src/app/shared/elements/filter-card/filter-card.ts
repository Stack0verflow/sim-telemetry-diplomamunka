import { Component, EventEmitter, Input, Output } from '@angular/core';
import { Card } from '../card/card';
import { Selector } from '../selector/selector';
import { Game } from '../../interfaces/Game';

@Component({
    selector: 'app-filter-card',
    imports: [Card, Selector],
    templateUrl: './filter-card.html',
    styleUrl: './filter-card.scss',
})
export class FilterCard {
    @Input() gameNames!: string[];
    @Input() trackNames!: string[];
    @Input() carNames!: string[];
    @Input() conditionNames!: string[];

    @Output() selectedGame = new EventEmitter<string>();
    @Output() selectedTrack = new EventEmitter<string>();
    @Output() selectedCar = new EventEmitter<string>();
    @Output() selectedConditions = new EventEmitter<string>();

    updateSelectedGame(selectedGame: string): void {
        this.selectedGame.emit(selectedGame);
    }

    updateSelectedTrack(selectedTrack: string): void {
        this.selectedTrack.emit(selectedTrack);
    }

    updateSelectedCar(selectedCar: string): void {
        this.selectedCar.emit(selectedCar);
    }

    updateSelectedConditions(selectedConditions: string): void {
        this.selectedConditions.emit(selectedConditions);
    }
}
