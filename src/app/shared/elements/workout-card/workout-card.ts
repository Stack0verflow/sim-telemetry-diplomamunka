import { Component, Input } from '@angular/core';
import { MatIcon } from '@angular/material/icon';
import { Workout } from '../../interfaces/Workout';

@Component({
    selector: 'app-workout-card',
    imports: [MatIcon],
    templateUrl: './workout-card.html',
    styleUrl: './workout-card.scss',
})
export class WorkoutCard {
    @Input() workout!: Workout | null;
    @Input() trackName?: string;
    @Input() titleText?: string;
    @Input() customClassList?: string = '';
}
