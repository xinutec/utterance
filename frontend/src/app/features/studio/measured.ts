import { DecimalPipe } from "@angular/common";
import { ChangeDetectionStrategy, Component, computed, effect, inject, input } from "@angular/core";
import { MatProgressBarModule } from "@angular/material/progress-bar";

import { RecordingsStore } from "../../recordings-store";
import { VoiceprintChart } from "./voiceprint-chart";
import { VowelSpace } from "./vowel-space";

/**
 * What the analyser found in a take, which everything above it is made from.
 * Fetched when it is looked at: it is a megabyte, and the music does not need it.
 */
@Component({
  selector: "app-measured",
  templateUrl: "./measured.html",
  styleUrl: "./measured.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [DecimalPipe, MatProgressBarModule, VoiceprintChart, VowelSpace],
})
export class Measured {
  readonly store = inject(RecordingsStore);
  readonly id = input.required<string>();

  /** This take once loaded; the store's open take may still be the last one. */
  readonly detail = computed(() => {
    const open = this.store.selected();
    return open?.meta.id === this.id() ? open : null;
  });

  constructor() {
    effect(() => {
      const id = this.id();
      if (this.store.selected()?.meta.id !== id) this.store.open(id);
    });
  }
}
