import { ChangeDetectionStrategy, Component, DestroyRef, computed, inject, linkedSignal, signal } from "@angular/core";
import { MAT_BOTTOM_SHEET_DATA, MatBottomSheetRef } from "@angular/material/bottom-sheet";
import { MatButtonModule } from "@angular/material/button";
import { MatButtonToggleModule } from "@angular/material/button-toggle";
import { MatIconModule } from "@angular/material/icon";
import { MatListModule } from "@angular/material/list";
import { MatProgressBarModule } from "@angular/material/progress-bar";

import { Player } from "../../audio/player";
import { Recorder } from "../../audio/recorder";
import { ControlsStore } from "../../controls-store";
import type { MoodChoice, RecordingMeta, Returns } from "../../models";
import { RecordingsStore } from "../../recordings-store";
import { Clock } from "../../shared/clock.pipe";
import { NOTHING_HEARD, microphoneTrouble } from "../../shared/microphone";
import { Recording } from "../../shared/recording";
import { rightNow } from "../../shared/right-now";
import { trimTo } from "./settings";

/** A take that is to play over the first: as what, from where, and how it comes back. */
export interface Joining {
  readonly take: RecordingMeta;
  readonly role: MoodChoice;
  /** Rounds of the first part until it joins in. */
  readonly at: number;
  readonly returns: Returns;
}

/** Asks for another part: sung now, over the music, or one of the takes there are. */
@Component({
  selector: "app-join-sheet",
  templateUrl: "./join-sheet.html",
  styleUrl: "./join-sheet.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    Clock,
    MatButtonModule,
    MatButtonToggleModule,
    MatIconModule,
    MatListModule,
    MatProgressBarModule,
    Recording,
  ],
})
export class JoinSheet {
  /** Whether it is to be sung. */
  readonly sing = inject<boolean>(MAT_BOTTOM_SHEET_DATA);
  readonly recorder = inject(Recorder);
  readonly store = inject(RecordingsStore);
  private readonly player = inject(Player);
  private readonly sheet = inject<MatBottomSheetRef<JoinSheet, Joining>>(MatBottomSheetRef);

  readonly roles = inject(ControlsStore).roles;
  /** What the others are not yet, for as long as there is anything. */
  readonly role = linkedSignal(() => this.roles()[(this.player.parts() - 1) % this.roles().length]);

  readonly about = computed(() => this.role()?.about);

  readonly takes = computed(() => this.store.recordings().filter((take) => take.role === "material"));

  readonly trouble = signal<string | null>(null);
  /** Sung, and on its way to the server or being listened to there. */
  readonly sent = signal(false);
  /** Seconds into the piece at which the microphone opened. */
  private from = 0;

  constructor() {
    if (!this.sing) return;
    this.start();
    // However it is closed, the microphone closes with it.
    inject(DestroyRef).onDestroy(() => {
      void this.recorder.cancel();
    });
  }

  start(): void {
    this.trouble.set(null);
    // It has to go on for as long as somebody sings.
    this.player.loops.set(true);
    this.listen().catch((err: unknown) => {
      this.trouble.set(microphoneTrouble(err));
    });
  }

  private async listen(): Promise<void> {
    await this.player.play();
    await this.recorder.start();
    this.from = this.player.now() - this.recorder.elapsedS();
  }

  async finish(): Promise<void> {
    const sung = await this.recorder.stop();
    if (!sung) {
      this.trouble.set(NOTHING_HEARD);
      return;
    }
    this.sent.set(true);
    this.store.upload(sung.wav, rightNow(), "material", (id) => {
      const take = this.store.take(id);
      if (!take) return;
      const began = this.from + sung.silenceS + (trimTo(take.voice, take)?.fromS ?? 0);
      const duration = this.player.durationS();
      // Where in a round it began. The piece may have come round since the microphone opened.
      const at = this.player.rounds(((began % duration) + duration) % duration) % 1;
      this.done(take, Math.round(at * 1000) / 1000, "together");
    });
  }

  choose(take: RecordingMeta): void {
    this.done(take, 0, "freely");
  }

  close(): void {
    this.store.clearError();
    this.sheet.dismiss();
  }

  private done(take: RecordingMeta, at: number, returns: Returns): void {
    const role = this.role();
    if (role) this.sheet.dismiss({ take, role, at, returns });
  }
}
