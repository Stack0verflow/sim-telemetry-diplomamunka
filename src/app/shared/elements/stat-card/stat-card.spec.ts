import { ComponentFixture, TestBed } from '@angular/core/testing';

import { StatCard } from './stat-card';

describe('StatCard', () => {
    let component: StatCard;
    let fixture: ComponentFixture<StatCard>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [StatCard],
        }).compileComponents();

        fixture = TestBed.createComponent(StatCard);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });

    it('classifies positive and negative changes', () => {
        component.statValue = 11;
        component.previousStatValue = 10;
        expect(component.getStatImprovementClass()).toBe('positive');

        component.statValue = 9;
        expect(component.getStatImprovementClass()).toBe('negative');
    });

    it('displays stat value, unit and improvement correctly', () => {
        component.statValue = 85;
        component.previousStatValue = 80;
        expect(component.getStatText()).toBe('85');
        expect(component.hasComparison()).toBeTrue();
        expect(component.getStatImprovement()).toBe('+5 in past 7 days');

        component.statUnit = '%';
        expect(component.getStatText()).toBe('85%');
        expect(component.hasComparison()).toBeTrue();
        expect(component.getStatImprovement()).toBe('+5% in past 7 days');

        component.statValue = 78;
        expect(component.getStatText()).toBe('78%');
        expect(component.hasComparison()).toBeTrue();
        expect(component.getStatImprovement()).toBe('-2% in past 7 days');
    });

    it('displays a dash and no comparison when the current value is missing', () => {
        component.statValue = null;
        component.previousStatValue = 50;

        expect(component.getStatText()).toBe('—');
        expect(component.hasComparison()).toBeFalse();
        expect(component.getStatImprovement()).toBe('');
    });

    it('treats zero as a valid score', () => {
        component.statValue = 0;
        component.previousStatValue = 0;

        expect(component.getStatText()).toBe('0');
        expect(component.hasComparison()).toBeTrue();
        expect(component.getStatImprovement()).toBe('+0 in past 7 days');
        expect(component.getStatImprovementClass()).toBe('neutral');
    });

    it('includes the unit when equal scores produce a zero change', () => {
        component.statValue = 85;
        component.previousStatValue = 85;
        component.statUnit = '%';

        expect(component.getStatImprovement()).toBe('+0% in past 7 days');
    });
});
