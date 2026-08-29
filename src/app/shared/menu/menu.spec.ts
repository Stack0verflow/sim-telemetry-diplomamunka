import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Menu } from './menu';
import { provideRouter } from '@angular/router';

describe('Menu', () => {
    let component: Menu;
    let fixture: ComponentFixture<Menu>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [Menu],
            providers: [provideRouter([])],
        }).compileComponents();

        fixture = TestBed.createComponent(Menu);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
