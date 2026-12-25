import { ChangeDetectionStrategy, Component, type ElementRef, input, viewChild } from "@angular/core";

import type { Knob } from "../../models";
import { paintCanvas } from "../../shared/canvas";
import { tint } from "./look";
import { type Settings, knobValue } from "./settings";
import { drawNight } from "./stage-picture";

/**
 * What some settings would look like on the stage, in the size of a thumb: as many
 * ribbons as voices, as far apart as they are spread, as restless and as bright as
 * they would sound. Drawn from the settings, so no mood needs a picture made for it.
 */
@Component({
  selector: "app-mood-picture",
  templateUrl: "./mood-picture.html",
  styleUrl: "./mood-picture.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MoodPicture {
  readonly settings = input.required<Settings>();
  readonly knobs = input.required<readonly Knob[]>();

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>("canvas");

  constructor() {
    paintCanvas(this.canvas, ({ ctx, width, height }) => {
      const settings = this.settings();
      // How far up its range each knob is, by the name this picture knows it by.
      const share = (name: Knob["name"]): number => {
        const knob = this.knobs().find((k) => k.name === name);
        return knob ? (knobValue(settings, knob) - knob.min) / (knob.max - knob.min) : 0.5;
      };
      draw(ctx, width, height, settings, share);
    });
  }
}

function draw(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  settings: Settings,
  share: (name: Knob["name"]) => number,
): void {
  drawNight(ctx, width, height);
  ctx.globalCompositeOperation = "lighter";
  const bright = 0.15 + 0.7 * share("tone");
  const haze = share("space");
  const reach = height * (0.12 + 0.3 * share("spread"));
  const waves = 0.6 + 3.2 * share("pace");
  const swing = height * (0.03 + 0.14 * share("reach"));
  // Only what follows every syllable trembles.
  const rough = 1 - Math.min(1, 12 * share("smooth"));

  if (settings.mapping.includes("field") || settings.mapping.includes("tonnetz")) {
    const voices = Math.max(1, Math.round(1 + 11 * share("voices")));
    for (let v = 0; v < voices; v++) {
      const up = voices > 1 ? v / (voices - 1) : 0;
      const middle = height * 0.56 + reach * (1 - 2 * up ** 0.8);
      const at = (x: number): number => {
        const phase = (x / width) * waves * 2 * Math.PI + v * 0.5;
        // Chords step from one height to the next; a flow never rests.
        const drift = settings.mapping.includes("tonnetz")
          ? Math.round(1.5 * Math.sin(phase + v)) / 1.5
          : Math.sin(phase);
        return middle + swing * drift + rough * 1.2 * Math.sin(phase * 7 + v * 2);
      };
      const paint = ctx.createLinearGradient(0, 0, width, 0);
      paint.addColorStop(0, tint(bright - 0.2, 0.9, 0.2 * up));
      paint.addColorStop(1, tint(bright + 0.2, 0.9, 0.2 * up));
      ctx.strokeStyle = paint;
      for (const [line, alpha] of [
        [2 + 9 * haze, 0.16],
        [1.6, 0.85],
      ] as const) {
        ctx.lineWidth = line;
        ctx.globalAlpha = alpha;
        ctx.beginPath();
        for (let x = 0; x <= width; x += 2) {
          if (x === 0) ctx.moveTo(x, at(x));
          else ctx.lineTo(x, at(x));
        }
        ctx.stroke();
      }
    }
  }
  if (settings.mapping.includes("notes")) {
    const notes = 4 + Math.round(6 * share("pace"));
    const trail = width * (0.08 + 0.3 * share("ring"));
    for (let i = 0; i < notes; i++) {
      const x = width * (0.08 + (0.86 * i) / notes);
      const y = height * (0.2 + 0.6 * ((i * 0.618) % 1));
      const paint = ctx.createLinearGradient(x, 0, x + trail, 0);
      paint.addColorStop(0, tint(bright + 0.15, 0.7, 0.2));
      paint.addColorStop(1, tint(bright + 0.15, 0));
      ctx.globalAlpha = 1;
      ctx.fillStyle = paint;
      ctx.fillRect(x, y - 0.8, trail, 1.6);
      ctx.fillStyle = tint(bright + 0.15, 0.2 + 0.2 * haze, 0.2);
      ctx.beginPath();
      ctx.arc(x, y, 4 + 3 * haze, 0, 2 * Math.PI);
      ctx.fill();
      ctx.fillStyle = tint(bright + 0.15, 1, 0.6);
      ctx.beginPath();
      ctx.arc(x, y, 1.8, 0, 2 * Math.PI);
      ctx.fill();
    }
  }
  ctx.globalAlpha = 1;
  ctx.globalCompositeOperation = "source-over";
}
