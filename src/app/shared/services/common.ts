import { Injectable } from '@angular/core';
import { Setup } from '../interfaces/Setup';
import { MatSnackBar } from '@angular/material/snack-bar';

@Injectable({
    providedIn: 'root',
})
export class Common {
    constructor(private snackBar: MatSnackBar) {}

    openSnackBar(
        message: string,
        panelType: string = 'info',
        actionText: string = 'Close',
        duration: number = 3000,
    ) {
        this.snackBar.open(message, actionText, {
            duration: duration,
            verticalPosition: 'top',
            horizontalPosition: 'right',
            panelClass: `snackbar-${panelType}`,
        });
    }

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

    formatMillisecondsToLapTime(
        lapTimeInMillis: number,
        hideZeroValues: boolean = false,
    ): string {
        const roundedLapTimeInMillis = Math.round(lapTimeInMillis);

        if (roundedLapTimeInMillis <= 0) {
            return '';
        }

        const timeInSeconds = Math.floor(roundedLapTimeInMillis / 1000);
        const minutes = Math.floor(timeInSeconds / 60);
        const seconds = timeInSeconds % 60;
        const millis = roundedLapTimeInMillis % 1000;

        if (hideZeroValues && minutes === 0) {
            return `${seconds.toString().padStart(2, '0')}.${millis.toString().padStart(3, '0')}`;
        }

        return `${minutes}:${seconds.toString().padStart(2, '0')}.${millis.toString().padStart(3, '0')}`;
    }

    getFavoriteSetups(): string[] {
        return JSON.parse(localStorage.getItem('favoriteSetups') ?? '[]') || [];
    }

    setFavoriteSetups(setupIds: string[]): void {
        localStorage.setItem('favoriteSetups', JSON.stringify(setupIds));
    }

    getSetupsToCompare(): Setup[] {
        return (
            JSON.parse(localStorage.getItem('setupsToCompare') ?? '[]') || []
        );
    }

    setSetupsToCompare(setups: Setup[]): void {
        localStorage.setItem('setupsToCompare', JSON.stringify(setups));
    }
}
