import { Injectable } from '@angular/core';
import { Setup } from '../interfaces/Setup';
import { MatSnackBar } from '@angular/material/snack-bar';
import { AnalysisFeedbackGroup } from '../interfaces/AnalysisFeedback';
import { ChallengeType, DailyChallenge } from '../interfaces/DailyChallenge';
import { TrackLayoutSVG } from '../interfaces/TrackLayoutSVG';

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
            horizontalPosition: 'center',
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

    formatCarIdToCarName(carId: string): string {
        return carId.replaceAll('_', ' ').replaceAll('gt', 'GT');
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

    // returns overall feedbacks to display the current training profile
    getOverallFeedbacks(): AnalysisFeedbackGroup {
        return {
            strengths: [
                {
                    feedback_type: 'strength',
                    message: 'consistent lap times across sessions',
                },
                {
                    feedback_type: 'strength',
                    message: 'smooth steering control and precision',
                },
                {
                    feedback_type: 'strength',
                    message: 'high corner entry speed',
                },
            ],
            weaknesses: [
                {
                    feedback_type: 'weakness',
                    message: 'inconsistent braking points',
                },
                {
                    feedback_type: 'weakness',
                    message: 'throttle application too aggressive',
                },
                {
                    feedback_type: 'weakness',
                    message: 'late apex timing on slow corners',
                },
            ],
            tips: [
                {
                    feedback_type: 'tip',
                    message:
                        'because you already carry high speed into the corner and have excellent steering control, you can afford to brake a touch earlier and still carry good speed through the apex',
                },
                {
                    feedback_type: 'tip',
                    message:
                        'on slow-speed corners, wait until the car is more rotated and past the apex before you start applying power progressively',
                },
            ],
        };
    }

    getDailyChallenges(): DailyChallenge[] {
        return [
            {
                id: '0fb077a7-fa1c-4282-8d5d-e8c40d227a45',
                name: 'Complete 10 consecutive valid laps',
                description:
                    'Focus on consistency over speed and maintain a sustainable pace',
                type: ChallengeType.validLap,
                target_value: 10,
                current_value: 10,
            },
            {
                id: '979949e2-2b44-45df-b5dd-19352c5d50fd',
                name: 'Achieve 92% consistency',
                description: 'Increase your consistency score in ACC above 92%',
                type: ChallengeType.consistency,
                target_value: 92,
                current_value: 91,
            },
            {
                id: '9d24a411-d609-47ae-8acd-388038bdedec',
                name: 'Drive 60 minutes in Spa',
                description:
                    'Spend at least 60 minutes on Circuit de Spa-Francorchamps',
                type: ChallengeType.time,
                layout_id: '70e2e250-95cd-4626-b768-135b1f9315ba',
                target_value: 60,
                current_value: 15,
            },
        ];
    }

    async loadTrackSVG(trackName: string): Promise<TrackLayoutSVG> {
        const svgRes = await fetch(
            `assets/track-layouts/${trackName.toLowerCase()}.svg`,
        );
        const svgText = await svgRes.text();

        const domParser = new DOMParser();
        const doc = domParser.parseFromString(svgText, 'image/svg+xml');

        const svg = doc.querySelector('svg');
        const path = doc.querySelector('path');

        if (svg && path) {
            return {
                viewbox: svg.getAttribute('viewbox') ?? '',
                path: path.getAttribute('d') ?? '',
            };
        }

        return {
            viewbox: '',
            path: '',
        };
    }
}
