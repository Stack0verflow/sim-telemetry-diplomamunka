import { signal, WritableSignal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Menu } from './menu';
import { provideRouter } from '@angular/router';
import { User as UserModel } from '../interfaces/User';
import { Auth } from '../services/auth';
import { User } from '../services/user';

describe('Menu', () => {
    let component: Menu;
    let fixture: ComponentFixture<Menu>;
    let authService: jasmine.SpyObj<Auth>;
    let userService: jasmine.SpyObj<User>;
    let currentUserState: WritableSignal<UserModel | null>;

    const authenticatedUser: UserModel = {
        id: 'user-1',
        username: 'Authenticated Driver',
        email: 'driver@example.com',
        createdAt: '2026-01-01T00:00:00.000Z',
        updatedAt: '2026-01-01T00:00:00.000Z',
    };

    beforeEach(async () => {
        currentUserState = signal<UserModel | null>(null);
        authService = jasmine.createSpyObj<Auth>('Auth', [], {
            currentUser: currentUserState.asReadonly(),
        });
        userService = jasmine.createSpyObj<User>('User', ['getGuestUsername']);

        userService.getGuestUsername.and.returnValue('Test Driver');

        await TestBed.configureTestingModule({
            imports: [Menu],
            providers: [
                provideRouter([]),
                { provide: Auth, useValue: authService },
                { provide: User, useValue: userService },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(Menu);
        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('loads and displays the guest username', () => {
        const username = fixture.nativeElement.querySelector(
            '#user p',
        ) as HTMLParagraphElement;

        expect(userService.getGuestUsername).toHaveBeenCalledOnceWith();
        expect(component.username()).toBe('Test Driver');
        expect(username.textContent?.trim()).toBe('Test Driver');
    });

    it('reacts when app initialization restores the current user', () => {
        const username = fixture.nativeElement.querySelector(
            '#user p',
        ) as HTMLParagraphElement;

        currentUserState.set(authenticatedUser);
        fixture.detectChanges();

        expect(component.username()).toBe(authenticatedUser.username);
        expect(username.textContent?.trim()).toBe(authenticatedUser.username);

        currentUserState.set(null);
        fixture.detectChanges();

        expect(component.username()).toBe('Test Driver');
        expect(username.textContent?.trim()).toBe('Test Driver');
    });

    it('links the user section to Account & Sync settings', () => {
        const userLink = fixture.nativeElement.querySelector(
            '#user',
        ) as HTMLAnchorElement;

        expect(userLink.tagName).toBe('A');
        expect(userLink.getAttribute('href')).toBe('/settings#account-sync');
        expect(userLink.getAttribute('aria-label')).toBe(
            'Open Account & Sync settings',
        );
    });

    it('closes and reopens the menu when the toggle button is clicked', () => {
        const menu = fixture.nativeElement.querySelector(
            '#menu',
        ) as HTMLElement;
        const toggleButton = fixture.nativeElement.querySelector(
            '#heading button',
        ) as HTMLButtonElement;

        expect(menu.classList.contains('closed')).toBeFalse();

        toggleButton.click();
        expect(menu.classList.contains('closed')).toBeTrue();

        toggleButton.click();
        expect(menu.classList.contains('closed')).toBeFalse();
    });
});
