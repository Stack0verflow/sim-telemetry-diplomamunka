import { ComponentFixture, TestBed } from '@angular/core/testing';

import { SessionAnalysis } from './session-analysis';
import { provideRouter } from '@angular/router';

describe('SessionAnalysis', () => {
    let component: SessionAnalysis;
    let fixture: ComponentFixture<SessionAnalysis>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [SessionAnalysis],
            providers: [provideRouter([])],
        }).compileComponents();

        fixture = TestBed.createComponent(SessionAnalysis);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
