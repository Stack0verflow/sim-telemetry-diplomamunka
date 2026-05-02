import { Pipe, PipeTransform } from '@angular/core';

@Pipe({
    name: 'replaceSpecialCharacters',
})
export class ReplaceSpecialCharactersPipe implements PipeTransform {
    transform(str: string): string {
        return str
            .replaceAll(/[^a-zA-Z0-9\s]+/g, ' ')
            .replaceAll(/\s+/g, ' ')
            .trim();
    }
}
