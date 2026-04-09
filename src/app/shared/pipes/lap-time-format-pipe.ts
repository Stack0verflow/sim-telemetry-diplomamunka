import { Pipe, PipeTransform } from '@angular/core';

@Pipe({
    name: 'lapTimeFormat',
})
export class LapTimeFormatPipe implements PipeTransform {
    transform(lapTimeInMillis: number): string {
        const timeInSeconds = Math.floor(lapTimeInMillis / 1000);
        const minutes = Math.floor(timeInSeconds / 60);
        const seconds = timeInSeconds % 60;
        const millis = lapTimeInMillis % 1000;

        return `${minutes}:${seconds.toString().padStart(2, '0')}.${millis.toString().padStart(3, '0')}`;
    }
}
