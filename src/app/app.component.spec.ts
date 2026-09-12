import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideRouter, Router } from '@angular/router';
import { AppComponent } from './app.component';
import { AppInitialization } from './shared/services/app-initialization';

/**
 * Test page component used for routing in AppComponent tests.
 */
@Component({
    template: '',
})
class TestPage {}

describe('AppComponent', () => {
    let fixture: ComponentFixture<AppComponent>;
    let finishLoading: jasmine.Spy;
    const loading = signal(true);
    const status = signal('Starting application…');

    beforeEach(async () => {
        loading.set(true);
        status.set('Starting application…');
        finishLoading = jasmine.createSpy('finishLoading');

        await TestBed.configureTestingModule({
            imports: [AppComponent],
            providers: [
                provideRouter([
                    { path: 'dashboard', component: TestPage },
                    { path: 'settings', component: TestPage },
                ]),
                {
                    provide: AppInitialization,
                    useValue: {
                        isLoading: loading.asReadonly(),
                        status: status.asReadonly(),
                        finishLoading,
                    },
                },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(AppComponent);
        fixture.detectChanges();
    });

    it('shows the full-page startup status while loading', () => {
        const loadingElement: HTMLElement | null =
            fixture.nativeElement.querySelector('#startup-loading');

        expect(loadingElement).not.toBeNull();
        expect(loadingElement?.getAttribute('role')).toBe('status');
        expect(loadingElement?.textContent).toContain('Starting application…');
        expect(loadingElement?.querySelector('mat-spinner')).not.toBeNull();
    });

    it('removes the startup screen when loading finishes', () => {
        loading.set(false);
        fixture.detectChanges();

        expect(
            fixture.nativeElement.querySelector('#startup-loading'),
        ).toBeNull();
    });

    it('marks a non-dashboard initial route ready after navigation', async () => {
        await TestBed.inject(Router).navigateByUrl('/settings');

        expect(finishLoading).toHaveBeenCalled();
    });

    it('leaves dashboard responsible for finishing its initial load', async () => {
        await TestBed.inject(Router).navigateByUrl('/dashboard');

        expect(finishLoading).not.toHaveBeenCalled();
    });
});
