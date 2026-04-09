import { ComponentFixture, TestBed } from '@angular/core/testing';

import { SessionAnalysis } from './session-analysis';

describe('SessionAnalysis', () => {
    let component: SessionAnalysis;
    let fixture: ComponentFixture<SessionAnalysis>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [SessionAnalysis],
        }).compileComponents();

        fixture = TestBed.createComponent(SessionAnalysis);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
