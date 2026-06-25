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
        await invoke('start_game', { gameId: this.game.id })
            .then(() =>
                this.commonService.openSnackBar('Starting game...', 'info'),
            )
            .catch((e) => this.commonService.openSnackBar(e, 'error'));
        this.router.navigate(['/live-session']);
    }
}
