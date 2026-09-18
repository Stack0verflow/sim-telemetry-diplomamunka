import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { Car } from './car';

describe('Car', () => {
    let service: Car;
    let command: string;

    beforeEach(() => {
        mockIPC((invokedCommand) => {
            command = invokedCommand;
            return [{ id: 'car-a' }];
        });
        TestBed.configureTestingModule({});
        service = TestBed.inject(Car);
    });

    afterEach(() => clearMocks());

    it('loads all cars through the expected command', async () => {
        const cars = await service.getAllCars();

        expect(command).toBe('get_all_cars');
        expect(cars).toEqual([{ id: 'car-a' } as never]);
    });
});
