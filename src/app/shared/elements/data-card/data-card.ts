import { Component, Input } from '@angular/core';

@Component({
    selector: 'app-data-card',
    imports: [],
    templateUrl: './data-card.html',
    styleUrl: './data-card.scss',
})
export class DataCard {
    @Input() labelText?: string;
    @Input() labelValue?: string;
    @Input() customClassList?: string = '';
    @Input() cardHeaderCustomClassList?: string = '';
    @Input() cardContentCustomClassList?: string = '';
}
