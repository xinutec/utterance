import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  type ElementRef,
  computed,
  inject,
  signal,
  viewChild,
} from "@angular/core";
import { takeUntilDestroyed } from "@angular/core/rxjs-interop";
import { MatButtonModule } from "@angular/material/button";
import { MAT_DIALOG_DATA, MatDialogModule, MatDialogRef } from "@angular/material/dialog";
import { MatIconModule } from "@angular/material/icon";
import { MatProgressBarModule } from "@angular/material/progress-bar";
import { MatSliderModule } from "@angular/material/slider";
import { Router } from "@angular/router";

import { Excerpt } from "../../audio/excerpt";
import { SAMPLE_RATE } from "../../audio/performance";
import { decodePcm, heardIn } from "../../audio/wav";
import type { RecordingMeta } from "../../models";
import { RecordingsApi } from "../../recordings-api";
import { RecordingsStore, explain } from "../../recordings-store";
import { paintCanvas } from "../../shared/canvas";
import { clock } from "../../shared/clock.pipe";

/** How finely it can be cut: in so many steps a second. And the least that can be left, in seconds. */
const STEPS = 10;
const LEAST_S = 1;

/** How much is heard of the end, when it is the end that was moved. */
const ENDING_S = 2;

/** Bars across the picture. */
const BARS = 120;

/** The loudest moment in each of so many equal stretches, against the loudest of all. */
export function outline(samples: Float32Array, bars: number): number[] {
  const each = samples.length / bars;
  const tops = Array.from({ length: bars }, (_, i) =>
    samples.subarray(Math.floor(i * each), Math.floor((i + 1) * each)).reduce((top, x) => Math.max(top, Math.abs(x)), 0),
  );
  const top = Math.max(...tops, Number.EPSILON);
  return tops.map((bar) => bar / top);
}

/** A take to cut, and the settings to hear what is left of it with. */
export interface Trimming {
  readonly take: RecordingMeta;
  readonly query: string;
}

/** What to keep of a take, chosen by eye and by ear. It goes to the take it makes. */
@Component({
  selector: "app-trim-dialog",
  templateUrl: "./trim-dialog.html",
  styleUrl: "./trim-dialog.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  // Or the space bar would play the piece behind it.
  host: { "(keydown.space)": "$event.stopPropagation()" },
  imports: [MatButtonModule, MatDialogModule, MatIconModule, MatProgressBarModule, MatSliderModule],
})
export class TrimDialog {
  private readonly trimming = inject<Trimming>(MAT_DIALOG_DATA);
  readonly take = this.trimming.take;
  readonly store = inject(RecordingsStore);
  private readonly dialog = inject<MatDialogRef<TrimDialog>>(MatDialogRef);
  private readonly router = inject(Router);

  readonly stepS = 1 / STEPS;
  /** The last step there is, or a hair before one that rounding took away. */
  readonly endS = Math.floor(this.take.durationS * STEPS + 0.01) / STEPS;
  readonly from = signal(0);
  readonly to = signal(this.endS);
  readonly lasts = computed(() => this.to() - this.from());
  /** Whether there would be anything to do. */
  readonly cuts = computed(
    () => this.lasts() >= LEAST_S - this.stepS / 2 && (this.from() > 0 || this.to() < this.endS),
  );

  readonly ready = signal(false);
  readonly listening = signal(false);
  readonly deaf = signal<string | null>(null);

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>("canvas");
  private readonly bars = signal<readonly number[]>([]);
  private readonly at = signal<number | null>(null);
  private excerpt: Excerpt | null = null;
  private frame = 0;

  constructor() {
    this.store.clearError();
    inject(RecordingsApi)
      .sound(this.take.id)
      .pipe(takeUntilDestroyed())
      .subscribe({
        next: (file) => {
          this.open(file);
        },
        error: (err: unknown) => {
          this.deaf.set(explain(err));
        },
      });

    paintCanvas(this.canvas, ({ ctx, width, height, theme }) => {
      const bars = this.bars();
      const each = width / Math.max(1, bars.length);
      bars.forEach((loud, i) => {
        const seconds = ((i + 0.5) / bars.length) * this.take.durationS;
        const tall = Math.max(1, loud * height);
        ctx.fillStyle = seconds >= this.from() && seconds <= this.to() ? theme.accent : theme.muted;
        ctx.globalAlpha = seconds >= this.from() && seconds <= this.to() ? 1 : 0.4;
        ctx.fillRect(i * each, (height - tall) / 2, each * 0.7, tall);
      });
      const at = this.at();
      if (at === null) return;
      ctx.globalAlpha = 1;
      ctx.fillStyle = theme.ink;
      ctx.fillRect((at / this.take.durationS) * width - 1, 0, 2, height);
    });

    inject(DestroyRef).onDestroy(() => {
      cancelAnimationFrame(this.frame);
      this.excerpt?.close();
    });
  }

  private open(file: ArrayBuffer): void {
    const [samples] = decodePcm(file);
    if (!samples?.length) {
      this.deaf.set("There is nothing in the recording.");
      return;
    }
    this.excerpt = new Excerpt(samples);
    this.bars.set(outline(samples, BARS));
    // To begin with, what comes before the voice and after it is left out.
    const heard = heardIn(samples, SAMPLE_RATE);
    this.from.set(Math.floor((heard.from / SAMPLE_RATE) * STEPS) / STEPS);
    this.to.set(Math.min(this.endS, Math.ceil((heard.to / SAMPLE_RATE) * STEPS) / STEPS));
    this.ready.set(true);
  }

  begin(seconds: number): void {
    this.from.set(seconds);
    if (this.listening()) this.listen();
  }

  end(seconds: number): void {
    this.to.set(seconds);
    if (this.listening()) this.listen(Math.max(this.from(), seconds - ENDING_S));
  }

  toggle(): void {
    if (this.listening()) this.hush();
    else this.listen();
  }

  private listen(from = this.from()): void {
    this.deaf.set(null);
    this.listening.set(true);
    this.excerpt
      ?.play(from, this.to(), () => {
        this.hush();
      })
      .catch(() => {
        this.hush();
        this.deaf.set("The sound could not be started.");
      });
    cancelAnimationFrame(this.frame);
    this.follow();
  }

  private follow(): void {
    this.at.set(this.excerpt?.at() ?? null);
    this.frame = requestAnimationFrame(() => {
      this.follow();
    });
  }

  private hush(): void {
    cancelAnimationFrame(this.frame);
    this.excerpt?.stop();
    this.listening.set(false);
    this.at.set(null);
  }

  cut(): void {
    this.hush();
    // What is left over after the last step belongs to an end that was not moved.
    const to = this.to() < this.endS ? this.to() : this.take.durationS;
    this.store.cut(this.take, this.from(), to, (id) => {
      // In the place this dialog has in the history, or closing it would go back from there.
      // From the new take, back is the one it was cut from.
      void this.router.navigateByUrl(`/take/${id}?${this.trimming.query}`, { replaceUrl: true }).then(() => {
        this.dialog.close();
      });
    });
  }

  /** A moment of it as the clock has it, and tenths. */
  readonly moment = (seconds: number): string => {
    const tenths = Math.round(seconds * 10);
    return `${clock(Math.floor(tenths / 10))}.${tenths % 10}`;
  };
}
