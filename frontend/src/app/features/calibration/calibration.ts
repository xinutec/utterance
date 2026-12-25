import { ChangeDetectionStrategy, Component, DestroyRef, computed, inject, signal } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";
import { MatProgressBarModule } from "@angular/material/progress-bar";
import { RouterLink } from "@angular/router";
import { scaffoldTitle } from "@xinutec/ui-scaffold";

import { Recorder } from "../../audio/recorder";
import { RecordingsStore } from "../../recordings-store";
import { CANNOT_RECORD, NOTHING_HEARD, microphoneTrouble } from "../../shared/microphone";
import { Recording } from "../../shared/recording";
import { STEPS, assess } from "./steps";

/**
 * The guided calibration: one take per step (see `steps.ts`), each checked for
 * usability. Nothing blocks — the person at the microphone knows things the
 * checks do not, like whether a van went past.
 */
@Component({
  selector: "app-calibration",
  templateUrl: "./calibration.html",
  styleUrl: "./calibration.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [MatButtonModule, MatIconModule, MatProgressBarModule, Recording, RouterLink],
})
export class Calibration {
  readonly store = inject(RecordingsStore);
  readonly recorder = inject(Recorder);

  readonly canRecord = Recorder.supported;
  readonly cannotRecord = CANNOT_RECORD;
  readonly trouble = signal<string | null>(null);

  readonly index = signal(0);
  /**
   * The step being shown, falling back to the first: `index` only moves within
   * bounds, so this beats guarding every binding.
   */
  readonly step = computed(() => STEPS[this.index()] ?? STEPS[0]);
  readonly isLast = computed(() => this.index() === STEPS.length - 1);

  /** The steps, each with whether there is a take of it already. */
  readonly steps = computed(() => {
    const done = new Set(
      this.store.recordings().filter((r) => r.role === "calibration").map((r) => r.label),
    );
    return STEPS.map((step) => ({ id: step.id, title: step.title, done: done.has(step.id) }));
  });
  readonly done = computed(() => this.steps()[this.index()]?.done ?? false);
  readonly complete = computed(() => this.steps().every((step) => step.done));

  /**
   * The verdict on the current step's take, derived from the open take (matched
   * by label), so it survives navigation and re-recording.
   */
  readonly verdict = computed(() => {
    const detail = this.store.selected();
    if (detail?.meta.label !== this.step().id) return null;
    return assess(this.step(), detail);
  });

  constructor() {
    scaffoldTitle(() => "Your voice");
    this.store.refresh();
    // However the page is left, the microphone closes with it.
    inject(DestroyRef).onDestroy(() => {
      void this.recorder.cancel();
    });
  }

  go(index: number): void {
    this.trouble.set(null);
    this.index.set(Math.max(0, Math.min(STEPS.length - 1, index)));
  }

  start(): void {
    this.trouble.set(null);
    this.store.clearError();
    this.recorder.start().catch((err: unknown) => {
      this.trouble.set(microphoneTrouble(err));
    });
  }

  async stop(): Promise<void> {
    const take = await this.recorder.stop();
    if (!take) {
      this.trouble.set(NOTHING_HEARD);
      return;
    }
    // Labelled with the step id, and declared calibration: these takes define
    // the speaker; everything else uploaded is material.
    this.store.upload(take.wav, this.step().id, "calibration", (id) => {
      this.store.open(id);
    });
  }

  async discard(): Promise<void> {
    await this.recorder.cancel();
  }
}
