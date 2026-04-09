import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Setups } from './setups';

describe('Setups', () => {
    let component: Setups;
    let fixture: ComponentFixture<Setups>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [Setups],
        }).compileComponents();

        fixture = TestBed.createComponent(Setups);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
