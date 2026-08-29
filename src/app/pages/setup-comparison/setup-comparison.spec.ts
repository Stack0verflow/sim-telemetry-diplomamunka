import { ComponentFixture, TestBed } from '@angular/core/testing';

import { SetupComparison } from './setup-comparison';

describe('SetupComparison', () => {
    let component: SetupComparison;
    let fixture: ComponentFixture<SetupComparison>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [SetupComparison],
        }).compileComponents();

        fixture = TestBed.createComponent(SetupComparison);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
