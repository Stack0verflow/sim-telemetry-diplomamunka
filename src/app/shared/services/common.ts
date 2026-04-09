import { Injectable } from '@angular/core';

@Injectable({
    providedIn: 'root',
})
export class Common {
    formatMsToHoursMinutesAndSeconds(
        timeInMillis: number,
        useColonDelimeter: boolean = true,
    ): string {
        if (!timeInMillis || timeInMillis <= 0) {
            return useColonDelimeter ? '00:00:00' : '0h 0m 0s';
        }

        const timeInSeconds = Math.floor(timeInMillis / 1000);
        const hours = Math.floor(timeInSeconds / 3600);
        const minutes = Math.floor((timeInSeconds % 3600) / 60);
        const seconds = timeInSeconds % 60;

        if (useColonDelimeter) {
            return (
                `${hours.toString().padStart(2, '0')}:` +
                `${minutes.toString().padStart(2, '0')}:` +
                `${seconds.toString().padStart(2, '0')}`
            );
        }

        return `${hours}h ${minutes}m ${seconds}s`;
    }
}
