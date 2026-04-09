import { Pipe, PipeTransform } from '@angular/core';

@Pipe({
    name: 'getDateSince',
    standalone: true,
})
export class GetDateSincePipe implements PipeTransform {
    transform(
        dateString: string,
        abbreviatedForm: boolean = false,
        appendAgo: boolean = true,
    ): string {
        if (!dateString) return '';

        const date = new Date(dateString);
        const now = new Date();
        // difference in seconds
        const diff = Math.floor((now.getTime() - date.getTime()) / 1000);

        if (diff < 60) {
            return abbreviatedForm ? 'Now' : 'Just now';
        }

        const minutes = Math.floor(diff / 60) % 60;
        const hours = Math.floor(diff / 3600) % 24;
        const days = Math.floor(diff / 86400) % 7;
        const weeks = Math.floor(diff / (86400 * 7)) % 4;
        const months = Math.floor(diff / (86400 * 30)) % 12; // 30 days
        const years = Math.floor(diff / (86400 * 365)); // 365 days

        const agoString = appendAgo ? ' ago' : '';

        if (years > 0)
            return abbreviatedForm
                ? years + 'y' + agoString
                : years + ' year' + (years > 1 ? 's' : '') + agoString;
        if (months > 0)
            return abbreviatedForm
                ? months + 'mo' + agoString
                : months + ' month' + (months > 1 ? 's' : '') + agoString;
        if (weeks > 0)
            return abbreviatedForm
                ? weeks + 'w' + agoString
                : weeks + ' week' + (weeks > 1 ? 's' : '') + agoString;
        if (days > 0)
            return abbreviatedForm
                ? days + 'd' + agoString
                : days + ' day' + (days > 1 ? 's' : '') + agoString;
        if (hours > 0)
            return abbreviatedForm
                ? hours + 'h' + agoString
                : hours + ' hour' + (hours > 1 ? 's' : '') + agoString;

        return abbreviatedForm
            ? minutes + 'm' + agoString
            : minutes + ' minute' + (minutes > 1 ? 's' : '') + agoString;
    }
}
