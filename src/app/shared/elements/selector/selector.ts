import { Component, EventEmitter, Input, Output } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { CapitalizePipe } from '../../pipes/capitalize-pipe';

@Component({
    selector: 'app-selector',
    imports: [MatIconModule, CapitalizePipe],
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

    getOptions(): string[] {
        return this.placeholder
            ? [this.placeholder, ...this.options]
            : this.options;
    }

    selectOption(option: string) {
        this.selectedOption = option;
        this.selectedChange.emit(option);
        this.isOpen = false;
    }
}
