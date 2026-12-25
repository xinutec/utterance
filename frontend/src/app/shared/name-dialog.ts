import { ChangeDetectionStrategy, Component, inject, signal } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MAT_DIALOG_DATA, MatDialogModule, MatDialogRef } from "@angular/material/dialog";
import { MatFormFieldModule } from "@angular/material/form-field";
import { MatInputModule } from "@angular/material/input";

/** What to ask a name for. */
export interface NameAsked {
  readonly title: string;
  readonly label: string;
  /** What it is called already, or might be. */
  readonly name: string;
  readonly action: string;
}

/** Asks for one name; closes with it, or with nothing. */
@Component({
  selector: "app-name-dialog",
  templateUrl: "./name-dialog.html",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [MatButtonModule, MatDialogModule, MatFormFieldModule, MatInputModule],
})
export class NameDialog {
  readonly asked = inject<NameAsked>(MAT_DIALOG_DATA);
  private readonly dialog = inject<MatDialogRef<NameDialog, string>>(MatDialogRef);

  readonly name = signal(this.asked.name);

  type(event: Event): void {
    if (event.target instanceof HTMLInputElement) this.name.set(event.target.value);
  }

  give(event: Event): void {
    event.preventDefault();
    const name = this.name().trim();
    if (name) this.dialog.close(name);
  }
}
