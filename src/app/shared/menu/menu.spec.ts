import { ComponentFixture, TestBed } from '@angular/core/testing';

import { Menu } from './menu';
import { provideRouter } from '@angular/router';
import { User } from '../services/user';

describe('Menu', () => {
    let component: Menu;
    let fixture: ComponentFixture<Menu>;
    let userService: jasmine.SpyObj<User>;

    beforeEach(async () => {
        userService = jasmine.createSpyObj<User>('User', ['getGuestUsername']);

        userService.getGuestUsername.and.returnValue('Test Driver');

        await TestBed.configureTestingModule({
            imports: [Menu],
            providers: [
                provideRouter([]),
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
        expect(component.username).toBe('Test Driver');
        expect(username.textContent?.trim()).toBe('Test Driver');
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
