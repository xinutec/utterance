import { ChangeDetectionStrategy, Component, DestroyRef, inject, signal } from "@angular/core";
import { MatBottomSheetRef } from "@angular/material/bottom-sheet";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";

import { Recorder, type Take } from "../../audio/recorder";
import { NOTHING_HEARD, microphoneTrouble } from "../../shared/microphone";
import { Recording } from "../../shared/recording";

/** Long enough to have a shape, short enough to hear back at once. */
const PLENTY_S = 30;

/** Records one take, from the moment it opens; closes with it, or with nothing. */
@Component({
  selector: "app-record-sheet",
  templateUrl: "./record-sheet.html",
  styleUrl: "./record-sheet.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [MatButtonModule, MatIconModule, Recording],
})
export class RecordSheet {
  readonly recorder = inject(Recorder);
  private readonly sheet = inject<MatBottomSheetRef<RecordSheet, Take>>(MatBottomSheetRef);

  readonly plentyS = PLENTY_S;
  readonly trouble = signal<string | null>(null);

  constructor() {
    this.start();
    // However it is closed, the microphone closes with it.
    inject(DestroyRef).onDestroy(() => {
      void this.recorder.cancel();
    });
  }

  start(): void {
    this.trouble.set(null);
    this.recorder.start().catch((err: unknown) => {
      this.trouble.set(microphoneTrouble(err));
    });
  }

  async finish(): Promise<void> {
    const take = await this.recorder.stop();
    if (take) this.sheet.dismiss(take);
    else this.trouble.set(NOTHING_HEARD);
  }

  discard(): void {
    this.sheet.dismiss();
  }
}
