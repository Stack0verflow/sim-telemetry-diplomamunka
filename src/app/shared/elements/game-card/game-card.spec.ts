import { ComponentFixture, TestBed } from '@angular/core/testing';

import { GameCard } from './game-card';
import { provideRouter } from '@angular/router';
import { Game } from '../../interfaces/Game';
import { Session as SessionService } from '../../services/session';

describe('GameCard', () => {
    let component: GameCard;
    let fixture: ComponentFixture<GameCard>;
    let sessionService: jasmine.SpyObj<SessionService>;

    beforeEach(async () => {
        sessionService = jasmine.createSpyObj<SessionService>('Session', [
            'getAllSessions',
        ]);
        sessionService.getAllSessions.and.resolveTo([]);

        await TestBed.configureTestingModule({
            imports: [GameCard],
            providers: [
                provideRouter([]),
                { provide: SessionService, useValue: sessionService },
            ],
        }).compileComponents();

        fixture = TestBed.createComponent(GameCard);

        const game: Game = {
            id: 'game-a',
            name: 'Game A',
            abbreviation: 'GA',
            is_auto_detected: false,
        };

        fixture.componentRef.setInput('game', game);

        component = fixture.componentInstance;
        fixture.detectChanges();
        await fixture.whenStable();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
