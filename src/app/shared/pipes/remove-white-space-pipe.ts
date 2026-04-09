import { Pipe, PipeTransform } from '@angular/core';

@Pipe({
    name: 'removeWhiteSpace',
})
export class RemoveWhiteSpacePipe implements PipeTransform {
    transform(str: string): string {
        return str.replaceAll(/\s+/g, '');
    }
}
