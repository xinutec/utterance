/**
 * The ground of the map: lines that lie as still, or are as restless, as it sounds there,
 * in the colour of the tone, and lights where bells ring. Drawn from the sounds themselves,
 * so that it is as true as the map is.
 */

import { tint } from "./look";
import { drawNight } from "./stage-picture";

/** What a sound looks like. Each of these goes from 0 to 1. */
export interface Feel {
  /** From the darkest tone to the brightest. */
  readonly bright: number;
  /** How quickly it goes by. */
  readonly quick: number;
  /** How much of the voice's quick movement is left in it. */
  readonly restless: number;
  /** How many sing. */
  readonly many: number;
  /** How long a bell rings. */
  readonly long: number;
  /** How far away it sounds. */
  readonly far: number;
}

/** What it is made of, by which it is drawn. */
export interface Made {
  readonly flow: boolean;
  readonly chords: boolean;
  readonly bells: boolean;
}

/** Pixels between two lines, and between two looks at what a line passes through. */
const LINE_PX = 19;
const LOOK_PX = 36;

/** The ground of a map, given what it sounds like from left to right and from the bottom up, 0..1. */
export function drawTerrain(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  made: Made,
  feel: (right: number, up: number) => Feel,
): void {
  drawNight(ctx, width, height);
  ctx.save();
  ctx.globalCompositeOperation = "lighter";
  ctx.lineJoin = "round";
  const lines = Math.max(1, Math.round(height / LINE_PX));
  const looks = Math.max(1, Math.ceil(width / LOOK_PX));
  for (let line = 0; line < lines; line++) {
    const middle = ((line + 0.5) * height) / lines;
    const seen = Array.from({ length: looks + 1 }, (_, i) => feel(i / looks, 1 - middle / height));
    const at = (x: number, of: keyof Feel): number => {
      const place = (x / width) * looks;
      const [from, to] = [seen[Math.floor(place)], seen[Math.min(looks, Math.floor(place) + 1)]];
      return from && to ? from[of] + (to[of] - from[of]) * (place % 1) : 0;
    };
    const paint = (alpha: number, light: number): CanvasGradient => {
      const along = ctx.createLinearGradient(0, 0, width, 0);
      seen.forEach((there, i) => {
        along.addColorStop(i / looks, tint(there.bright, alpha, light));
      });
      return along;
    };

    // Where in its turn a wave is: it turns faster where it is quicker, without a break.
    const points: { x: number; y: number; turn: number }[] = [];
    let turn = line * 0.38;
    for (let x = 0; x <= width; x += 2) {
      turn += 2 / (22 + 120 * (1 - at(x, "quick")) ** 1.5);
      const restless = at(x, "restless");
      const swing = 1.2 + 6.5 * restless;
      const wave = Math.sin(2 * Math.PI * turn);
      // Chords step from one height to the next; a flow never rests.
      const slow = made.chords ? Math.round(1.6 * wave) / 1.6 : wave;
      const quick = restless * Math.sin(2 * Math.PI * turn * 5.3 + line);
      points.push({ x, y: middle + swing * slow + 1.6 * quick, turn });
    }
    if (made.flow || made.chords) {
      const many = seen.reduce((sum, s) => sum + s.many, 0) / seen.length;
      const far = seen.reduce((sum, s) => sum + s.far, 0) / seen.length;
      for (const [thick, style] of [
        [5 + 9 * far, paint(0.1, 0)],
        [1 + 1.6 * many, paint(0.55, 0.1)],
      ] as const) {
        ctx.strokeStyle = style;
        ctx.lineWidth = thick;
        ctx.beginPath();
        for (const { x, y } of points) ctx.lineTo(x, y);
        ctx.stroke();
      }
    }
    if (made.bells) {
      // One struck at every other turn, higher and lower.
      points.forEach(({ x, turn }, i) => {
        const before = points[i - 1];
        if (!before || Math.floor(turn) === Math.floor(before.turn)) return;
        const y = middle + (((Math.floor(turn) * 0.618 + line * 0.31) % 1) - 0.5) * LINE_PX;
        star(ctx, x, y, 8 + 60 * at(x, "long") ** 1.5, at(x, "bright"), at(x, "far"));
      });
    }
  }
  ctx.restore();
}

/** A bell: a light, and what is left of it afterwards. */
function star(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  trail: number,
  colour: number,
  far: number,
): void {
  const along = ctx.createLinearGradient(x, 0, x + trail, 0);
  along.addColorStop(0, tint(colour, 0.6, 0.2));
  along.addColorStop(1, tint(colour, 0));
  ctx.fillStyle = along;
  ctx.fillRect(x, y - 0.7, trail, 1.4);
  for (const [size, alpha, light] of [
    [3 + 3 * far, 0.22, 0.2],
    [1.5, 0.95, 0.55],
  ] as const) {
    ctx.fillStyle = tint(colour, alpha, light);
    ctx.beginPath();
    ctx.arc(x, y, size, 0, 2 * Math.PI);
    ctx.fill();
  }
}
