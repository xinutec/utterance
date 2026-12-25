import { DecimalPipe } from "@angular/common";
import { ChangeDetectionStrategy, Component, computed, effect, inject, signal } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatExpansionModule } from "@angular/material/expansion";
import { MatIconModule } from "@angular/material/icon";
import { MatProgressBarModule } from "@angular/material/progress-bar";
import { Router, RouterLink } from "@angular/router";
import { Sheets } from "@xinutec/ui-scaffold";

import { asWav, bareName } from "../../audio/decode";
import { Recorder, type Take } from "../../audio/recorder";
import type { VoiceSummary } from "../../models";
import { RecordingsApi } from "../../recordings-api";
import { RecordingsStore } from "../../recordings-store";
import { Feedback } from "../../shared/feedback";
import { CANNOT_RECORD } from "../../shared/microphone";
import { Wheel } from "../studio/wheel";
import { RecordSheet } from "./record-sheet";
import { TakeRow } from "./take-row";

/** What there is to play, the voice it is played in, and a way to make more. */
@Component({
  selector: "app-takes",
  templateUrl: "./takes.html",
  styleUrl: "./takes.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    DecimalPipe,
    MatButtonModule,
    MatExpansionModule,
    MatIconModule,
    MatProgressBarModule,
    RouterLink,
    TakeRow,
    Wheel,
  ],
})
export class Takes {
  readonly store = inject(RecordingsStore);
  private readonly api = inject(RecordingsApi);
  private readonly feedback = inject(Feedback);
  private readonly router = inject(Router);
  private readonly sheets = inject(Sheets);

  readonly canRecord = Recorder.supported;
  readonly cannotRecord = CANNOT_RECORD;

  readonly material = computed(() => this.store.recordings().filter((t) => t.role === "material"));
  readonly vowels = computed(() => this.store.recordings().filter((t) => t.role === "calibration"));

  /** What the vowels make of the speaker: nothing while there are too few, and undefined until that is known. */
  readonly voice = signal<VoiceSummary | null | undefined>(undefined);
  readonly notes = computed(() => this.voice()?.notes.map((d) => d.cents) ?? []);

  constructor() {
    this.store.refresh();
    // The voice is what its recordings make it, so whenever they change.
    const from = computed(() => this.vowels().map((t) => t.id + t.label).join());
    effect(() => {
      if (!this.store.listed()) return;
      if (from() === "") {
        this.voice.set(null);
        return;
      }
      this.api.voice().subscribe({
        next: (voice) => {
          this.voice.set(voice);
        },
        // Too little to go on yet, which the card says by having no wheel.
        error: () => {
          this.voice.set(null);
        },
      });
    });
  }

  record(): void {
    this.sheets
      .open<RecordSheet, never, Take>(RecordSheet, { disableClose: true })
      .afterDismissed()
      .subscribe((take) => {
        if (take) this.add(take.wav, new Date().toLocaleString(undefined, WHEN));
      });
  }

  async chosen(event: Event): Promise<void> {
    const input = event.target;
    if (!(input instanceof HTMLInputElement)) return;
    const file = input.files?.[0];
    // Cleared, so that choosing the same file again still counts as a choice.
    input.value = "";
    if (!file) return;
    try {
      this.add(await asWav(file), bareName(file));
    } catch {
      this.feedback.tell(`${file.name} is not audio this browser can read`);
    }
  }

  private add(wav: Blob, label: string): void {
    this.store.upload(wav, label, "material", (id) => {
      void this.router.navigate(["/take", id]);
    });
  }
}

/** What a take is called until somebody gives it a name: when it was, in a bar's width. */
const WHEN: Intl.DateTimeFormatOptions = {
  day: "numeric",
  month: "short",
  hour: "2-digit",
  minute: "2-digit",
};
