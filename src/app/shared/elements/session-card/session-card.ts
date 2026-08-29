import { Component, Input } from '@angular/core';
import { Session } from '../../interfaces/Session';
import { MatIconModule } from '@angular/material/icon';
import { MatButtonModule } from '@angular/material/button';
import { RouterLink } from '@angular/router';
import { LapTimeFormatPipe } from '../../pipes/lap-time-format-pipe';
import { DatePipe } from '@angular/common';
import { Common } from '../../services/common';
import { CapitalizePipe } from '../../pipes/capitalize-pipe';
import { UnitConversion } from '../../services/unit-conversion';
import { UnitType } from '../../types/UnitConversion';

@Component({
    selector: 'app-session-card',
    imports: [
        MatIconModule,
        MatButtonModule,
        RouterLink,
        LapTimeFormatPipe,
        DatePipe,
        CapitalizePipe,
    ],
    templateUrl: './session-card.html',
    styleUrl: './session-card.scss',
})
export class SessionCard {
    @Input() session!: Session;
    @Input() gameName!: string;
    @Input() trackName!: string;
    @Input() carName!: string;
    @Input() showNavButton?: boolean = true;
    @Input() showBestLap?: boolean = true;

    constructor(
        private commonService: Common,
        private unitConversionService: UnitConversion,
    ) {}

    getBestLapTime(): number {
        return this.session.laps.sort((a, b) => a.lap_time - b.lap_time)[0]
            .lap_time;
    }

    getSessionLength(): string {
        return this.commonService.formatMsToHoursMinutesAndSeconds(
            this.session.length,
        );
    }

    getSessionAverageTemperature(): string {
        const temperature = this.unitConversionService.convert(
            this.session.average_temperature,
            UnitType.TEMPERATURE,
        );
        return `${temperature.value.toFixed(1)} ${temperature.unit}`;
    }
}
