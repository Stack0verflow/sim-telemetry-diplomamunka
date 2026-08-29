import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Settings } from './settings';
import { provideRouter } from '@angular/router';

describe('Settings', () => {
    let component: Settings;
    let fixture: ComponentFixture<Settings>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [Settings],
            providers: [provideRouter([])],
        }).compileComponents();

        fixture = TestBed.createComponent(Settings);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
