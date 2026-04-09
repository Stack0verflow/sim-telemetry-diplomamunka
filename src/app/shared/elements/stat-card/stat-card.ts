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
    @Input() statValue!: number;
    @Input() statUnit: string = '';
    @Input() previousStatValue?: number;

    improvementClass: 'positive' | 'neutral' | 'negative' = 'neutral';

    getStatImprovement(): string {
        if (!this.previousStatValue) {
            return '';
        }

        const improvement: number = this.statValue - this.previousStatValue;
        const improvementText: string =
            improvement >= 0 ? `+${improvement}` : improvement.toString();

        return `${improvementText}${this.statUnit} Since Last Week`;
    }

    getStatImprovementClass(): string {
        if (!this.previousStatValue) {
            return 'neutral';
        }

        const improvement: number = this.statValue - this.previousStatValue;
        this.improvementClass =
            improvement > 0
                ? 'positive'
                : improvement < 0
                  ? 'negative'
                  : 'neutral';

        return this.improvementClass;
    }
}
