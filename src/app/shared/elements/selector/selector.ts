import {
    Component,
    ElementRef,
    EventEmitter,
    HostListener,
    Input,
    Output,
} from '@angular/core';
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
    // if we need to return the id of the object instead of the displayed text
    @Input() dataObjects?: any[];
    @Input() selectedOption: string | null = null;
    @Input() placeholder?: string;
    @Input() labelText?: string;

    @Output() selectedChange = new EventEmitter<string>();

    isOpen = false;

    constructor(private elementRef: ElementRef<HTMLElement>) {}

    @HostListener('document:click', ['$event'])
    closeDropdownOnOutsideClick(event: MouseEvent): void {
        // if the dropdown is not open or the click event target is inside the component, do nothing
        if (
            !this.isOpen ||
            this.elementRef.nativeElement.contains(event.target as Node)
        ) {
            return;
        }

        // otherwise, close the dropdown
        this.isOpen = false;
    }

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

        // if dataObjects is provided, emit the id of the selected object, otherwise emit the selected option string
        if (this.dataObjects) {
            const selectedIndex: number = this.options.findIndex(
                (o) => o === this.selectedOption,
            );
            const objectId: string | null =
                this.dataObjects.at(selectedIndex)?.id || null;
            this.selectedChange.emit(objectId || option);
        } else {
            this.selectedChange.emit(option);
        }

        this.isOpen = false;
    }
}
