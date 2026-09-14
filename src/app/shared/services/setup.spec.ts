import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { Setup } from './setup';

describe('Setup', () => {
    let service: Setup;
    let command: string;

    beforeEach(() => {
        mockIPC((invokedCommand) => {
            command = invokedCommand;
            return [{ id: 'setup-a' }];
        });
        TestBed.configureTestingModule({});
        service = TestBed.inject(Setup);
    });

    afterEach(() => clearMocks());

    it('loads all setups through the expected command', async () => {
        const setups = await service.getAllSetups();

        expect(command).toBe('get_all_setups');
        expect(setups).toEqual([{ id: 'setup-a' } as never]);
    });
});
