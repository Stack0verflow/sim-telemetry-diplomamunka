import { Routes } from '@angular/router';
import { environment } from '../environments/environment';

const developerRoutes: Routes = environment.developerTools
    ? [
          {
              path: 'corner-map-editor',
              loadComponent: () =>
                  import('./pages/corner-map-editor/corner-map-editor').then(
                      (module) => module.CornerMapEditor,
                  ),
              canDeactivate: [
                  (component: { canDeactivate: () => boolean }) =>
                      component.canDeactivate(),
              ],
          },
      ]
    : [];

export const routes: Routes = [
    {
        path: 'dashboard',
        loadComponent: () =>
            import('./pages/dashboard/dashboard').then((m) => m.Dashboard),
    },
    {
        path: 'lap-comparison',
        loadComponent: () =>
            import('./pages/lap-comparison/lap-comparison').then(
                (m) => m.LapComparison,
            ),
    },
    {
        path: 'live-session',
        loadComponent: () =>
            import('./pages/live-session/live-session').then(
                (m) => m.LiveSession,
            ),
    },
    {
        path: 'session-analysis',
        loadComponent: () =>
            import('./pages/session-analysis/session-analysis').then(
                (m) => m.SessionAnalysis,
            ),
    },
    {
        path: 'sessions',
        loadComponent: () =>
            import('./pages/sessions/sessions').then((m) => m.Sessions),
    },
    {
        path: 'settings',
        loadComponent: () =>
            import('./pages/settings/settings').then((m) => m.Settings),
    },
    {
        path: 'setups',
        loadComponent: () =>
            import('./pages/setups/setups').then((m) => m.Setups),
    },
    {
        path: 'setup-comparison',
        loadComponent: () =>
            import('./pages/setup-comparison/setup-comparison').then(
                (m) => m.SetupComparison,
            ),
    },
    {
        path: 'training',
        loadComponent: () =>
            import('./pages/training/training').then((m) => m.Training),
    },
    ...developerRoutes,
    {
        path: '',
        redirectTo: '/dashboard',
        pathMatch: 'full',
    },
    {
        path: '**',
        redirectTo: '/dashboard',
    },
];
