import { Component, inject } from '@angular/core';
import { NavigationEnd, Router, RouterOutlet } from '@angular/router';
import { MatProgressSpinnerModule } from '@angular/material/progress-spinner';
import { filter, take } from 'rxjs';
import { Menu } from './shared/menu/menu';
import { AppInitialization } from './shared/services/app-initialization';

@Component({
    selector: 'app-root',
    imports: [RouterOutlet, MatProgressSpinnerModule, Menu],
    templateUrl: './app.component.html',
    styleUrl: './app.component.scss',
})
export class AppComponent {
    readonly appInitialization = inject(AppInitialization);
    readonly router = inject(Router);

    constructor() {
        // the dashboard page keeps the startup overlay visible until its own data is ready
        // other initial routes can be revealed once startup finishes
        this.router.events
            .pipe(
                filter(
                    (event): event is NavigationEnd =>
                        event instanceof NavigationEnd,
                ),
                take(1),
            )
            .subscribe((event) => {
                const path = event.urlAfterRedirects.split(/[?#]/, 1)[0];

                // call the finishLoading method if the current route is not the dashboard,
                // as only the dashboard has its own loading logic
                if (path !== '/dashboard') {
                    this.appInitialization.finishLoading();
                }
            });
    }
}
