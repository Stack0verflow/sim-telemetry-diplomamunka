import { Component, Input } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatDialogModule } from '@angular/material/dialog';

@Component({
    selector: 'app-confirm-dialog',
    imports: [MatButtonModule, MatDialogModule],
    templateUrl: './confirm-dialog.html',
    styleUrl: './confirm-dialog.scss',
})
export class ConfirmDialog {
    @Input() title!: string;
    @Input() description!: string;
    @Input() confirmButtonTitle: string = 'Yes';
    @Input() cancelButtonTitle: string = 'No';
}
