import { Component, ElementRef, ViewChild } from '@angular/core';
import { RouterLink, RouterLinkActive } from '@angular/router';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { User as UserService } from '../../shared/services/user';

@Component({
    selector: 'app-menu',
    imports: [RouterLink, MatIconModule, MatButtonModule, RouterLinkActive],
    templateUrl: './menu.html',
    styleUrl: './menu.scss',
})
export class Menu {
    @ViewChild('menu') menuElement!: ElementRef<HTMLElement>;

    username: string = 'Franz Hermann';

    constructor(private userService: UserService) {
        this.username = this.userService.getGuestUsername();
    }

    toggleMenu() {
        if (this.menuElement.nativeElement.classList.contains('closed')) {
            this.menuElement.nativeElement.classList.remove('closed');
        } else {
            this.menuElement.nativeElement.classList.add('closed');
        }
    }
}
