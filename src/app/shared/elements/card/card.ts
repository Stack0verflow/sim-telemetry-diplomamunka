import { Component, Input } from '@angular/core';

@Component({
    selector: 'app-card',
    imports: [],
    templateUrl: './card.html',
    styleUrl: './card.scss',
})
export class Card {
    @Input() hasTitle?: boolean = true;
    @Input() customClassList?: string = '';
    @Input() cardContentCustomClassList?: string = '';
}
