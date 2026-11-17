import {
    Component,
    computed,
    ElementRef,
    ViewChild,
    inject,
} from '@angular/core';
import { RouterLink, RouterLinkActive } from '@angular/router';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { User as UserService } from '../../shared/services/user';
import { Auth } from '../../shared/services/auth';
import { AiChat } from '../services/ai-chat';

@Component({
    selector: 'app-menu',
    imports: [RouterLink, MatIconModule, MatButtonModule, RouterLinkActive],
    templateUrl: './menu.html',
    styleUrl: './menu.scss',
})
export class Menu {
    @ViewChild('menu') menuElement!: ElementRef<HTMLElement>;

    private readonly userService = inject(UserService);
    private readonly authService = inject(Auth);
    readonly aiChat = inject(AiChat);

    readonly currentUser = this.authService.currentUser;
    readonly username = computed(
        () =>
            this.currentUser()?.username ?? this.userService.getGuestUsername(),
    );

    toggleMenu() {
        if (this.menuElement.nativeElement.classList.contains('closed')) {
            this.menuElement.nativeElement.classList.remove('closed');
        } else {
            this.menuElement.nativeElement.classList.add('closed');
        }
    }
}
