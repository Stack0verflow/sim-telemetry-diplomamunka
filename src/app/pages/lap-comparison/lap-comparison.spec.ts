import { ComponentFixture, TestBed } from '@angular/core/testing';

import { LapComparison } from './lap-comparison';

describe('LapComparison', () => {
    let component: LapComparison;
    let fixture: ComponentFixture<LapComparison>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [LapComparison],
        }).compileComponents();

        fixture = TestBed.createComponent(LapComparison);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
