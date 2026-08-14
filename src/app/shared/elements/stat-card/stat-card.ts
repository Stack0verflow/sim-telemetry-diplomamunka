import { Component, Input } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';

@Component({
    selector: 'app-stat-card',
    imports: [MatIconModule],
    templateUrl: './stat-card.html',
    styleUrl: './stat-card.scss',
})
export class StatCard {
    @Input() titleIcon!: string;
    @Input() titleText!: string;
    @Input() statValue: number | null = null;
    @Input() statUnit: string = '';
    @Input() previousStatValue: number | null = null;

    improvementClass: 'positive' | 'neutral' | 'negative' = 'neutral';

    getStatText(): string {
        return this.statValue === null
            ? '—'
            : `${this.statValue}${this.statUnit}`;
    }

    // checks if both current and previous values are present
    hasComparison(): boolean {
        return this.statValue !== null && this.previousStatValue !== null;
    }

    getStatImprovement(): string {
        if (!this.hasComparison()) {
            return '';
        }

        const improvement: number = this.statValue! - this.previousStatValue!;
        const improvementText: string =
            improvement >= 0 ? `+${improvement}` : improvement.toString();

        return `${improvementText}${this.statUnit} in past 7 days`;
    }

    getStatImprovementClass(): string {
        if (!this.hasComparison()) {
            return 'neutral';
        }

        const improvement: number = this.statValue! - this.previousStatValue!;
        this.improvementClass =
            improvement > 0
                ? 'positive'
                : improvement < 0
                  ? 'negative'
                  : 'neutral';

        return this.improvementClass;
    }
}
