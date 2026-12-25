import { ChangeDetectionStrategy, Component, type ElementRef, inject, input, viewChild } from "@angular/core";

import { Recorder } from "../audio/recorder";
import { paintCanvas } from "./canvas";
import { Clock } from "./clock.pipe";

/** Quieter than this is drawn as silence, in decibels: a room, not a voice. */
const FLOOR_DB = -54;

/** What the microphone hears, as it hears it: the clock, and the last few seconds of level. */
@Component({
  selector: "app-recording",
  templateUrl: "./recording.html",
  styleUrl: "./recording.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Clock],
})
export class Recording {
  readonly recorder = inject(Recorder);

  /** Seconds worth aiming for, or none. */
  readonly targetS = input<number>();

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>("canvas");

  constructor() {
    paintCanvas(this.canvas, ({ ctx, width, height, theme }) => {
      const levels = this.recorder.levels();
      const each = 4;
      levels.forEach((peak, i) => {
        // The newest at the right edge, as if it were being written there.
        const x = width - (levels.length - i) * each;
        const loud = 1 - Math.max(FLOOR_DB, 20 * Math.log10(peak + 1e-6)) / FLOOR_DB;
        const tall = Math.max(2, loud * height);
        // At full scale it is not loud but broken, and worth seeing before the end.
        ctx.fillStyle = peak > 0.985 ? theme.warm : theme.accent;
        ctx.beginPath();
        ctx.roundRect(x, (height - tall) / 2, each - 1.5, tall, 1.25);
        ctx.fill();
      });
    });
  }
}
