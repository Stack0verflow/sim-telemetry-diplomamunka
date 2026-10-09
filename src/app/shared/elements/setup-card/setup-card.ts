import { Component, EventEmitter, Input, Output } from '@angular/core';
import { MatExpansionModule } from '@angular/material/expansion';
import { Setup } from '../../interfaces/Setup';
import { MatIconModule } from '@angular/material/icon';
import { MatButtonModule } from '@angular/material/button';
import { CapitalizePipe } from '../../pipes/capitalize-pipe';
import { SetupValueWithoutId } from '../../interfaces/SetupValueWithoutId';

@Component({
    selector: 'app-setup-card',
    imports: [
        MatIconModule,
        MatButtonModule,
        CapitalizePipe,
        MatExpansionModule,
    ],
    templateUrl: './setup-card.html',
    styleUrl: './setup-card.scss',
})
export class SetupCard {
    @Input() setup!: Setup;
    @Input() favoriteSetups!: string[];
    @Input() setupsToCompare!: Setup[];
    @Input() gameName!: string;
    @Input() trackName!: string;
    @Input() carName!: string;
    @Input() bestLapTime?: string;
    @Input() customClassList?: string = '';
    @Input() showIcons?: boolean = true;
    @Input() showBackButton?: boolean = true;
    @Input() showDifferences?: boolean = false;
    @Input() cloudActionPending: boolean = false;

    @Output() close = new EventEmitter<void>();
    @Output() cloudAction = new EventEmitter<Setup>();
    @Output() updateFavoriteSetups = new EventEmitter<string[]>();
    @Output() updateCompareStatus = new EventEmitter<Setup[]>();
    @Output() delete = new EventEmitter<void>();

    closeCard(): void {
        this.close.emit();
    }

    getGroupedValues() {
        const grouped = this.setup.values.reduce(
            (v, item) => {
                if (!v[item.category]) {
                    v[item.category] = [];
                }

                v[item.category].push(item);
                return v;
            },
            {} as Record<string, SetupValueWithoutId[]>,
        );

        return Object.entries(grouped).map(([category, items]) => ({
            category,
            items,
        }));
    }

    isSetupFavorite(): boolean {
        return this.favoriteSetups.includes(this.setup.id);
    }

    isSetupSelectedToCompare(): boolean {
        return (
            this.setupsToCompare.findIndex((s) => s.id === this.setup.id) !== -1
        );
    }

    /**
     * Requests a cloud action for the current setup if no action is pending.
     * This is used to trigger synchronization or removal actions for the setup.
     *
     * If a cloud action is already pending for the current setup, the request will be ignored.
     */
    requestCloudAction(): void {
        if (this.cloudActionPending) {
            return;
        }

        this.cloudAction.emit(this.setup);
    }

    toggleFavoriteStatus(): void {
        const setupId = this.setup.id;
        if (this.favoriteSetups.includes(setupId)) {
            this.favoriteSetups = this.favoriteSetups.filter(
                (s) => s !== setupId,
            );
        } else {
            this.favoriteSetups.push(setupId);
        }

        this.updateFavoriteSetups.emit(this.favoriteSetups);
    }

    toggleCompareStatus(): void {
        const setupIds: string[] = this.setupsToCompare.flatMap((s) => s.id);
        if (setupIds.includes(this.setup.id)) {
            this.setupsToCompare = this.setupsToCompare.filter(
                (s) => s.id !== this.setup.id,
            );
        } else if (this.setupsToCompare.length < 3) {
            this.setupsToCompare.push(this.setup);
        } else {
            // if it's a new setup and there are already 3 saved setups,
            // send back an oversized array to trigger warning message
            this.updateCompareStatus.emit([
                this.setup,
                ...this.setupsToCompare,
            ]);
            return;
        }

        this.updateCompareStatus.emit(this.setupsToCompare);
    }

    deleteSetup(): void {
        this.delete.emit();
    }

    // checks if the given setup value is different than any other setup value (in the same category)
    isValueDifferent(key: string): boolean {
        if (!this.showDifferences) {
            return false;
        }

        const values: Set<number> = new Set(
            this.setupsToCompare
                .flatMap((s) => s.values)
                .filter((v) => v.key === key)
                .flatMap((v) => v.value),
        );

        return values.size > 1;
    }

    getRoundedValue(value: number): number {
        if (!Number.isFinite(value)) {
            return value;
        }

        return Math.round(value * 100) / 100;
    }
}
