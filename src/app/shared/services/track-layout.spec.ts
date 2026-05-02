import { TestBed } from '@angular/core/testing';

import { TrackLayout } from './track-layout';

describe('TrackLayout', () => {
    let service: TrackLayout;

    beforeEach(() => {
        TestBed.configureTestingModule({});
        service = TestBed.inject(TrackLayout);
    });

    it('should be created', () => {
        expect(service).toBeTruthy();
    });
});
