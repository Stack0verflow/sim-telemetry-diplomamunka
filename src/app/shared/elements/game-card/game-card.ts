import { Component, Input, OnInit } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { Game } from '../../interfaces/Game';
import { Router, RouterLink } from '@angular/router';
import { RemoveWhiteSpacePipe } from '../../pipes/remove-white-space-pipe';
import { LowerCasePipe } from '@angular/common';
import { GetDateSincePipe } from '../../pipes/get-date-since-pipe';
import { Session } from '../../interfaces/Session';
import { Session as SessionService } from '../../services/session';
import { invoke } from '@tauri-apps/api/core';
import { Common } from '../../services/common';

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
export class GameCard implements OnInit {
    @Input() game!: Game;
    lastPlayed: string = new Date(
        Date.now() - Math.floor(Math.random() * 10000) * 60 * 1000,
    ).toString();

    sessions: Session[] = [];

    constructor(
        private commonService: Common,
        private sessionService: SessionService,
        private router: Router,
    ) {}

    ngOnInit(): void {
        this.loadInitialData();
    }

    async loadInitialData(): Promise<void> {
        this.sessions = await this.sessionService.getAllSessions();
    }

    getLastPlayedDate(): string {
        return this.sessions
            .filter((s) => s.game_id === this.game.id)
            .sort((a, b) => (a.ended_at <= b.ended_at ? 1 : -1))
            .map((s) => s.ended_at)[0];
    }

    getSessionNumber(): number {
        return this.sessions.filter((s) => s.game_id === this.game.id).length;
    }

    async startGame(): Promise<void> {
        try {
            // invoke the start_game command in the backend with the game id
            await invoke('start_game', { gameId: this.game.id });

            // if it is was successful then navigate to the live session page and start the session automatically
            this.commonService.openSnackBar('Starting game...', 'info');
            await this.router.navigate(['/live-session'], {
                info: { autoStartSession: true },
            });
        } catch (error) {
            const message =
                typeof error === 'string'
                    ? error
                    : error instanceof Error
                      ? error.message
                      : 'Failed to start game';
            this.commonService.openSnackBar(message, 'error');
        }
    }
}
