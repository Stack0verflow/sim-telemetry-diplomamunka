import { Component, Input } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { Game } from '../../interfaces/Game';
import { RouterLink } from '@angular/router';
import { RemoveWhiteSpacePipe } from '../../pipes/remove-white-space-pipe';
import { LowerCasePipe } from '@angular/common';
import { GetDateSincePipe } from '../../pipes/get-date-since-pipe';
import { environment } from '../../../../environments/environment';
import { Session } from '../../interfaces/Session';

@Component({
    selector: 'app-game-card',
    imports: [
        MatIconModule,
        MatButtonModule,
        RouterLink,
        RemoveWhiteSpacePipe,
        LowerCasePipe,
        GetDateSincePipe,
    ],
    templateUrl: './game-card.html',
    styleUrl: './game-card.scss',
})
export class GameCard {
    @Input() game!: Game;
    lastPlayed: string = new Date(
        Date.now() - Math.floor(Math.random() * 10000) * 60 * 1000,
    ).toString();

    sessions: Session[] = environment.sessions;

    getLastPlayedDate(): string {
        return this.sessions
            .filter((s) => s.gameId === this.game.id)
            .sort((a, b) => (a.endedAt <= b.endedAt ? 1 : -1))
            .map((s) => s.endedAt)[0];
    }

    getSessionNumber(): number {
        return this.sessions.filter((s) => s.gameId === this.game.id).length;
    }
}
