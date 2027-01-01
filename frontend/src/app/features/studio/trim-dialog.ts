import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  type ElementRef,
  type WritableSignal,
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

import { Excerpt } from "../../audio/excerpt";
import { Player } from "../../audio/player";
import { decodePcm } from "../../audio/wav";
import type { RecordingMeta } from "../../models";
import { RecordingsApi } from "../../recordings-api";
import { explain } from "../../recordings-store";
import { paintCanvas } from "../../shared/canvas";
import { clock } from "../../shared/clock.pipe";
import { parts, trimTo } from "./settings";
import { StudioState } from "./studio-state";

/** How finely it can be trimmed: in so many steps a second. And the least that can be left, in seconds. */
const STEPS = 10;
const LEAST_S = 1;

/** How much is heard of the end, when it is the end that was moved. */
const ENDING_S = 2;

/** Bars across the picture: fine enough to see a pause between two words. */
const BARS = 240;

/** The loudest moment in each of so many equal stretches, against the loudest of all. */
export function outline(samples: Float32Array, bars: number): number[] {
  const each = samples.length / bars;
  const tops = Array.from({ length: bars }, (_, i) =>
    samples.subarray(Math.floor(i * each), Math.floor((i + 1) * each)).reduce((top, x) => Math.max(top, Math.abs(x)), 0),
  );
  const top = Math.max(...tops, Number.EPSILON);
  return tops.map((bar) => bar / top);
}

/** A part of the piece, and the take it is made from. */
export interface Trimming {
  readonly which: number;
  readonly take: RecordingMeta;
}

/** What a part is to play of its take, chosen by eye and by ear. Opened from a page with a piece. */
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
  private readonly state = inject(StudioState);
  private readonly dialog = inject<MatDialogRef<TrimDialog>>(MatDialogRef);

  private readonly take = this.trimming.take;
  private readonly now = parts(this.state.settings())[this.trimming.which]?.trim ?? null;

  readonly stepS = 1 / STEPS;
  /** The last step there is, or a hair before one that rounding took away. */
  readonly endS = Math.floor(this.take.durationS * STEPS + 0.01) / STEPS;
  // Where it is trimmed already, or else about the voice: most often that is all there is to do.
  private readonly start = this.now ?? this.take.voice;
  readonly from = signal(Math.floor(this.start.fromS * STEPS + 0.01) / STEPS);
  readonly to = signal(Math.min(this.endS, Math.ceil(this.start.toS * STEPS - 0.01) / STEPS));
  readonly lasts = computed(() => this.to() - this.from());

  private readonly trim = computed(() => trimTo({ fromS: this.from(), toS: this.to() }, this.take));
  /** Whether it would be another than it is now, and enough to make music of. */
  readonly changes = computed(() => {
    const [now, then] = [this.now, this.trim()];
    const same = now?.fromS === then?.fromS && now?.toS === then?.toS;
    return !same && this.lasts() > LEAST_S - this.stepS / 2;
  });

  readonly ready = signal(false);
  readonly listening = signal(false);
  readonly deaf = signal<string | null>(null);

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>("canvas");
  private readonly bars = signal<readonly number[]>([]);
  private readonly at = signal<number | null>(null);
  private excerpt: Excerpt | null = null;
  private frame = 0;

  constructor() {
    inject(Player).pause();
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
      const [bars, from, to] = [this.bars(), this.from(), this.to()];
      const each = width / Math.max(1, bars.length);
      bars.forEach((loud, i) => {
        const seconds = ((i + 0.5) / bars.length) * this.take.durationS;
        const played = seconds >= from && seconds <= to;
        const tall = Math.max(1, loud * height);
        ctx.fillStyle = played ? theme.accent : theme.muted;
        ctx.globalAlpha = played ? 1 : 0.4;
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
    this.ready.set(true);
  }

  /** Material says where a handle is when it is let go; this is on the way there. */
  drag(end: WritableSignal<number>, event: Event): void {
    if (event.target instanceof HTMLInputElement) end.set(event.target.valueAsNumber);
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

  done(): void {
    this.state.trim(this.trimming.which, this.trim());
    this.dialog.close();
  }

  /** A moment of it as the clock has it, and tenths. */
  readonly moment = (seconds: number): string => {
    const tenths = Math.round(seconds * 10);
    return `${clock(Math.floor(tenths / 10))}.${tenths % 10}`;
  };
}
