import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { Car as CarInterface } from '../../shared/interfaces/Car';

@Injectable({
    providedIn: 'root',
})
export class Car {
    getAllCars(): Promise<CarInterface[]> {
        return invoke('get_all_cars');
    }
}
