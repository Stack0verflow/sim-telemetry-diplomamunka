import { Component, Input } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { CapitalizePipe } from '../../pipes/capitalize-pipe';

@Component({
    selector: 'app-data-field',
    imports: [MatIconModule, CapitalizePipe],
    templateUrl: './data-field.html',
    styleUrl: './data-field.scss',
})
export class DataField {
    @Input() titleIcon!: string;
    @Input() titleText!: string;
    @Input() dataText!: string;
}
