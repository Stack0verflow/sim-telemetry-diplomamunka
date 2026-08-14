import { ComponentFixture, TestBed } from '@angular/core/testing';

import { SetupCard } from './setup-card';
import { provideRouter } from '@angular/router';
import { Setup } from '../../interfaces/Setup';

describe('SetupCard', () => {
    let component: SetupCard;
    let fixture: ComponentFixture<SetupCard>;

    beforeEach(async () => {
        await TestBed.configureTestingModule({
            imports: [SetupCard],
            providers: [provideRouter([])],
        }).compileComponents();

        const setup: Setup = {
            id: 'setup-a',
            name: 'Test Setup',
            user_id: null,
            game_id: 'game-a',
            track_id: 'track-a',
            car_id: 'car-a',
            conditions: 'dry',
            created_at: '2026-08-14T00:00:00Z',
            last_updated_at: '2026-08-14T00:00:00Z',
            is_synced: false,
            source_path: '',
            values_hash: 'hash-a',
            values: [],
        };

        fixture = TestBed.createComponent(SetupCard);

        fixture.componentRef.setInput('setup', setup);
        fixture.componentRef.setInput('favoriteSetups', []);
        fixture.componentRef.setInput('setupsToCompare', []);
        fixture.componentRef.setInput('gameName', 'Game A');
        fixture.componentRef.setInput('trackName', 'Track A');
        fixture.componentRef.setInput('carName', 'Car A');

        component = fixture.componentInstance;
        fixture.detectChanges();
    });

    it('should create', () => {
        expect(component).toBeTruthy();
    });
});
