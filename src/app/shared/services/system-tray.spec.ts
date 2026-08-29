import { TestBed } from '@angular/core/testing';

import { SystemTray } from './system-tray';

describe('SystemTray', () => {
    let service: SystemTray;

    beforeEach(() => {
        TestBed.configureTestingModule({});
        service = TestBed.inject(SystemTray);
    });

    it('should be created', () => {
        expect(service).toBeTruthy();
    });
});
