import { Component, EventEmitter, Input, Output } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';

@Component({
    selector: 'app-selector',
    imports: [MatIconModule],
    templateUrl: './selector.html',
    styleUrl: './selector.scss',
})
export class Selector {
    @Input() options: string[] = [];
    @Input() selectedOption: string | null = null;
    @Input() placeholder?: string;
    @Input() labelText?: string;

    @Output() selectedChange = new EventEmitter<string>();

    isOpen = false;

    toggleDropdown() {
        this.isOpen = !this.isOpen;
    }

    selectOption(option: string) {
        this.selectedOption = option;
        this.selectedChange.emit(option);
        this.isOpen = false;
    }
}
