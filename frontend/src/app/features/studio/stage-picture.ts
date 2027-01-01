/** Drawing a moment of a piece: what sounds now, what is coming and what has been. */

import type { Part } from "../../models";
import { type Bar, type Look, type Palette, type Spark, type Star, tint } from "./look";

/** Where the present is, from the left: more of what is coming than of what has been. */
const PRESENT = 0.36;

/** Pixels a second takes. */
export const PIXELS_PER_SECOND = 42;

/** Pixels between points of a ribbon. */
const POINT_PX = 3;

/** Width of a strip, in pixels: one is drawn within a frame, and a wider one is seen to be. */
const STRIP_PX = 160;

/** Strips held on to beyond those in view. */
const SPARE = 4;

/** Which pitches are in view, in octaves. */
export interface View {
  low: number;
  high: number;
}

/** What there is behind every piece, and before one has arrived. */
export function drawNight(ctx: CanvasRenderingContext2D, width: number, height: number): void {
  const sky = ctx.createLinearGradient(0, 0, 0, height);
  sky.addColorStop(0, "rgb(10 9 28)");
  sky.addColorStop(1, "rgb(23 16 48)");
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, width, height);
}

/** Height on the stage of a pitch. */
function heightOf(pitch: number, { low, high }: View, height: number): number {
  return height * (0.94 - 0.8 * ((pitch - low) / (high - low)));
}

/** Let the night back over what is past and what is still to come, so the present stands out. */
export function drawVeil(ctx: CanvasRenderingContext2D, width: number, height: number): void {
  const veil = ctx.createLinearGradient(0, 0, width, 0);
  const night = (alpha: number): string => `rgb(16 12 38 / ${alpha})`;
  veil.addColorStop(0, night(0.9));
  veil.addColorStop(PRESENT * 0.5, night(0.58));
  veil.addColorStop(PRESENT, night(0));
  veil.addColorStop(PRESENT + 0.02, night(0.34));
  veil.addColorStop(1, night(0.76));
  ctx.fillStyle = veil;
  ctx.fillRect(0, 0, width, height);
}

/** The sky lights up around the present with how loud it is there. */
export function drawGlow(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  look: Look,
  now: number,
  strength: number,
): void {
  const presentX = Math.round(width * PRESENT);
  const loud = look.ribbons.map((ribbon) => sample(ribbon.width, now / look.stepS));
  const glow = 0.25 + sum(loud) / Math.max(1, loud.length);
  const light = ctx.createRadialGradient(presentX, height * 0.6, 0, presentX, height * 0.6, height * 1.1);
  light.addColorStop(0, tint(colourAt(look, now), 0.2 * Math.min(1, glow) * strength, 0, look.palette));
  light.addColorStop(1, tint(colourAt(look, now), 0, 0, look.palette));
  ctx.save();
  ctx.globalCompositeOperation = "lighter";
  ctx.fillStyle = light;
  ctx.fillRect(0, 0, width, height);
  ctx.restore();
}

/** A beat in view: how many seconds before the present or after it, and whether a bar begins with it. */
export interface Beat {
  readonly away: number;
  readonly bar: boolean;
}

/** Beats in a bar. The backend counts as many. */
const IN_A_BAR = 4;

/**
 * The beats of a piece about a moment, by its first part: each of its rounds begins with a
 * bar. `times` says when one comes that begins at a moment of the piece, which may be more
 * than once.
 */
export function beatsAbout(
  { beatS, plays }: Pick<Part, "beatS" | "plays">,
  times: (startS: number) => readonly number[],
  now: number,
  { before, after }: { readonly before: number; readonly after: number },
): Beat[] {
  if (!beatS) return [];
  return plays.rounds.flatMap((round) => {
    const count = Math.round((plays.arrangements[round.plays]?.durationS ?? 0) / beatS);
    return times(round.startS).flatMap((starts) => {
      const from = Math.max(0, Math.ceil((now - before - starts) / beatS));
      const to = Math.min(count - 1, Math.floor((now + after - starts) / beatS));
      return Array.from({ length: Math.max(0, to - from + 1) }, (_, i) => ({
        away: starts + (from + i) * beatS - now,
        bar: (from + i) % IN_A_BAR === 0,
      }));
    });
  });
}

/** The beat: a faint line for each, and one a little plainer where a bar begins. */
export function drawBeats(ctx: CanvasRenderingContext2D, width: number, height: number, beats: readonly Beat[]): void {
  for (const { away, bar } of beats) {
    ctx.fillStyle = `rgb(255 255 255 / ${bar ? 0.14 : 0.06})`;
    ctx.fillRect(Math.round(width * PRESENT + away * PIXELS_PER_SECOND) - 0.5, 0, 1, height);
  }
}

/** The present: a line of light. */
export function drawPresent(ctx: CanvasRenderingContext2D, width: number, height: number): void {
  const line = ctx.createLinearGradient(0, 0, 0, height);
  line.addColorStop(0, "rgb(255 255 255 / 0)");
  line.addColorStop(0.3, "rgb(255 255 255 / 0.32)");
  line.addColorStop(0.8, "rgb(255 255 255 / 0.32)");
  line.addColorStop(1, "rgb(255 255 255 / 0)");
  ctx.fillStyle = line;
  ctx.fillRect(Math.round(width * PRESENT) - 0.5, 0, 1, height);
}

/** Seconds of a piece in view before the present, and after it. */
export function inView(width: number): { readonly before: number; readonly after: number } {
  const present = Math.round(width * PRESENT);
  return { before: present / PIXELS_PER_SECOND, after: (width - present) / PIXELS_PER_SECOND };
}

/**
 * Once through a part, on a stage of one size. What does not move but only goes by is drawn once,
 * in strips, and laid down again at every frame; what lights up as it is reached is
 * drawn on top. Drawing all of it every time took a phone longer than a frame lasts.
 */
export class Picture {
  private readonly strips = new Map<number, HTMLCanvasElement>();
  /** How large things are drawn. */
  private readonly scale: number;

  constructor(
    readonly look: Look,
    /** The pitches it is drawn for: all of the piece's, and not only its own. */
    private readonly range: Readonly<View>,
    readonly width: number,
    readonly height: number,
    readonly density: number,
  ) {
    // Larger on a larger stage, but not as fast as it grows, and by its narrow side: a
    // phone held upright is tall and has no room for thick voices.
    this.scale = (Math.min(width, height) / 325) ** 0.8;
  }

  /** Whether this is a picture of that, among those pitches, at that size. */
  shows(look: Look, { low, high }: Readonly<View>, width: number, height: number, density: number): boolean {
    const alike = low === this.range.low && high === this.range.high;
    return look === this.look && alike && width === this.width && height === this.height && density === this.density;
  }

  /**
   * Draw what lights up at the moment `now` seconds in, every voice at its height on the
   * present. `sounding` lights it, `lively` lets things move that nobody moved, and
   * `presence` below 1 is a soft part, or one on its way in or out.
   */
  light(
    ctx: CanvasRenderingContext2D,
    view: View,
    now: number,
    { sounding, lively, presence }: { sounding: boolean; lively: boolean; presence: number },
  ): void {
    const { width, height, look, scale } = this;
    const presentX = Math.round(width * PRESENT);
    const x = (at: number): number => presentX + (at - now) * PIXELS_PER_SECOND;
    const y = (pitch: number): number => heightOf(pitch, view, height);
    const colour = colourAt(look, now);
    const place = now / look.stepS;
    const loud = look.ribbons.map((ribbon) => sample(ribbon.width, place));

    ctx.save();
    ctx.globalAlpha = presence;
    // Light on light is brighter, so voices that cross shine there.
    ctx.globalCompositeOperation = "lighter";

    for (const star of look.strikes) {
      const age = now - star.at;
      if (age < 0 || age > star.rings) continue;
      const size = starSize(star, scale);
      const [cx, cy] = [x(star.at), y(star.pitch)];
      const lit = Math.exp((-3.5 * age) / star.rings);
      if (cx < -20 && lit < 0.05) continue;
      dot(ctx, cx, cy, size, star.colour, lit, look.palette);
      if (lively && age < 1) {
        ctx.strokeStyle = tint(star.colour, 0.55 * (1 - age) ** 2, 0.4, look.palette);
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.arc(cx, cy, size + 26 * Math.sqrt(age) * star.size, 0, 2 * Math.PI);
        ctx.stroke();
      }
    }
    if (sounding) {
      for (const spark of look.sparks) {
        if (now >= spark.at && now < spark.at + spark.lasts + 0.08) scatter(ctx, spark, x(spark.at), height, 0.8);
      }
    }
    look.ribbons.forEach((ribbon, v) => {
      const strength = loud[v] ?? 0;
      if (strength < 0.03) return;
      dot(ctx, presentX, y(sample(ribbon.pitch, place)), (1.4 + 5 * strength) * scale, colour, 1, look.palette);
    });
    ctx.restore();
  }

  /** Lay down what goes by, as it lies at the moment `now` seconds in. */
  lay(ctx: CanvasRenderingContext2D, view: View, now: number, presence: number): void {
    const { width, height, range } = this;
    const left = now * PIXELS_PER_SECOND - Math.round(width * PRESENT);
    const first = Math.max(0, Math.floor(left / STRIP_PX));
    const last = Math.min(this.count - 1, Math.floor((left + width) / STRIP_PX));
    // The strips were drawn with all of the piece in view; the view may be on its way
    // there from the piece before.
    const stretch = (range.high - range.low) / (view.high - view.low);
    const top = heightOf(range.low, view, height) - stretch * heightOf(range.low, range, height);
    ctx.save();
    ctx.globalAlpha = presence;
    ctx.globalCompositeOperation = "lighter";
    for (let i = first; i <= last; i++) {
      ctx.drawImage(this.strip(i), i * STRIP_PX - left, top, STRIP_PX, height * stretch);
    }
    ctx.restore();
  }

  private get count(): number {
    return Math.ceil((this.look.durationS * PIXELS_PER_SECOND) / STRIP_PX);
  }

  private strip(i: number): HTMLCanvasElement {
    const held = this.strips.get(i);
    if (held) return held;
    const strip = document.createElement("canvas");
    strip.width = Math.round(STRIP_PX * this.density);
    strip.height = Math.round(this.height * this.density);
    const ctx = strip.getContext("2d");
    if (ctx) {
      ctx.setTransform(this.density, 0, 0, this.density, 0, 0);
      drawStrip(ctx, this.look, this.range, i * STRIP_PX, this.height, this.scale);
    }
    this.strips.set(i, strip);
    // The one farthest from here goes first.
    const farthest = [...this.strips.keys()].sort((a, b) => Math.abs(b - i) - Math.abs(a - i))[0];
    const enough = Math.ceil(this.width / STRIP_PX) + SPARE;
    if (this.strips.size > enough && farthest !== undefined) this.strips.delete(farthest);
    return strip;
  }
}

/** Everything that only goes by, from `left` pixels into the piece, one strip wide. */
function drawStrip(
  ctx: CanvasRenderingContext2D,
  look: Look,
  range: Readonly<View>,
  left: number,
  height: number,
  scale: number,
): void {
  ctx.globalCompositeOperation = "lighter";
  look.ribbons.forEach((_, v) => {
    drawRibbon(ctx, look, v, range, left, height, scale);
  });
  const x = (at: number): number => at * PIXELS_PER_SECOND - left;
  for (const star of look.strikes) {
    const trail = Math.min(star.rings * 0.35, 3) * PIXELS_PER_SECOND;
    const cx = x(star.at);
    if (cx > STRIP_PX + 20 || cx + trail < -20) continue;
    const cy = heightOf(star.pitch, range, height);
    const size = starSize(star, scale);
    const paint = ctx.createLinearGradient(cx, 0, cx + trail, 0);
    paint.addColorStop(0, tint(star.colour, 0.45, 0.2, look.palette));
    paint.addColorStop(1, tint(star.colour, 0, 0, look.palette));
    ctx.fillStyle = paint;
    ctx.beginPath();
    ctx.moveTo(cx, cy - size * 0.55);
    ctx.lineTo(cx + trail, cy);
    ctx.lineTo(cx, cy + size * 0.55);
    ctx.fill();
    dot(ctx, cx, cy, size, star.colour, 0.6, look.palette);
  }
  for (const spark of look.sparks) {
    const cx = x(spark.at);
    if (cx < STRIP_PX && cx + spark.lasts * PIXELS_PER_SECOND + 4 > 0) scatter(ctx, spark, cx, height, 0.5);
  }
  drawMelody(ctx, look, range, left, height);
}

/** One voice, in strokes from haze to light. */
function drawRibbon(
  ctx: CanvasRenderingContext2D,
  look: Look,
  v: number,
  range: Readonly<View>,
  left: number,
  height: number,
  scale: number,
): void {
  const ribbon = look.ribbons[v];
  if (!ribbon) return;
  // The higher the voice the lighter, so a dozen can be told apart.
  const light = 0.28 * (v / Math.max(1, look.ribbons.length - 1));
  const paint = (alpha: number): CanvasGradient => {
    const along = ctx.createLinearGradient(0, 0, STRIP_PX, 0);
    for (let i = 0; i <= 5; i++) {
      const at = (left + (i / 5) * STRIP_PX) / PIXELS_PER_SECOND;
      along.addColorStop(i / 5, tint(colourAt(look, at), alpha, light, look.palette));
    }
    return along;
  };
  // Together short of full, or they would clip toward white and lose their colour.
  const [haze, halo, body, core] = [paint(0.07), paint(0.13), paint(0.48), paint(0.34)];

  let run: Point[] = [];
  const finish = (): void => {
    if (run.length > 1) {
      // From nothing at no breath, or where one strip has some and the next has none there
      // would be an edge.
      if (run.some((p) => p.breath > 0)) band(ctx, run, haze, (p) => p.half * 11 * p.breath);
      band(ctx, run, halo, (p) => p.half * 2.4 + 1);
      band(ctx, run, body, (p) => p.half);
      band(ctx, run, core, (p) => p.half * 0.3);
    }
    run = [];
  };
  for (let x = -POINT_PX; x <= STRIP_PX + POINT_PX; x += POINT_PX) {
    const place = (left + x) / PIXELS_PER_SECOND / look.stepS;
    const loud = sample(ribbon.width, place);
    if (loud <= 0.02) {
      finish();
      continue;
    }
    run.push({
      x,
      y: heightOf(sample(ribbon.pitch, place), range, height),
      half: (0.6 + 5.4 * loud) * scale,
      breath: sample(look.breath, place),
    });
  }
  finish();
}

/** One point along a voice. */
interface Point {
  readonly x: number;
  readonly y: number;
  /** Half as thick as it is loud, and how much of it is breath. */
  readonly half: number;
  readonly breath: number;
}

function band(
  ctx: CanvasRenderingContext2D,
  points: readonly Point[],
  style: CanvasGradient,
  half: (p: Point) => number,
): void {
  ctx.fillStyle = style;
  ctx.beginPath();
  for (const p of points) ctx.lineTo(p.x, p.y - half(p));
  // And back along the underside.
  for (const p of [...points].reverse()) ctx.lineTo(p.x, p.y + half(p));
  ctx.closePath();
  ctx.fill();
}

/** Octaves between two points of the melody that nobody sings: the pitch was misread, or began again. */
const LEAP = 0.4;

/** What the voice itself sang, through the music it became. */
function drawMelody(
  ctx: CanvasRenderingContext2D,
  look: Look,
  range: Readonly<View>,
  left: number,
  height: number,
): void {
  const each = look.melodyS / Math.max(1, look.melody.length);
  const first = Math.max(0, Math.floor(left / PIXELS_PER_SECOND / each) - 1);
  const last = Math.ceil((left + STRIP_PX) / PIXELS_PER_SECOND / each) + 1;
  ctx.lineWidth = 1.5;
  ctx.lineJoin = "round";
  ctx.lineCap = "round";
  ctx.strokeStyle = `rgb(255 255 255 / ${look.leads ? 0.75 : 0.3})`;
  ctx.beginPath();
  // Where the line has got to, or nowhere.
  let before = NaN;
  for (let i = first; i <= Math.min(last, look.melody.length - 1); i++) {
    const pitch = look.melody[i] ?? NaN;
    if (!Number.isNaN(pitch)) {
      const x = (i + 0.5) * each * PIXELS_PER_SECOND - left;
      const y = heightOf(pitch, range, height);
      if (Math.abs(pitch - before) < LEAP) ctx.lineTo(x, y);
      else ctx.moveTo(x, y);
    }
    before = pitch;
  }
  ctx.stroke();
}

/** One consonant: a scatter of light along the top, where the hiss is. */
function scatter(
  ctx: CanvasRenderingContext2D,
  { at, lasts, height: pitch, strength }: Spark,
  x: number,
  height: number,
  alpha: number,
): void {
  const length = Math.max(4, lasts * PIXELS_PER_SECOND);
  ctx.fillStyle = `rgb(214 226 255 / ${(strength * alpha).toFixed(3)})`;
  const grains = 3 + Math.round(strength * 7);
  for (let i = 0; i < grains; i++) {
    // Scattered, and in the same place every time.
    const across = (i * 0.618 + at * 7.3) % 1;
    const up = (i * 0.381 + at * 3.7) % 1;
    const y = height * (0.13 - 0.09 * pitch) + (up - 0.5) * height * 0.07;
    ctx.fillRect(x + across * length, y, 1.3, 1.3 + 2.4 * strength);
  }
}

/** A point of light with a halo. */
function dot(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  colour: number,
  strength: number,
  palette: Palette,
): void {
  const halo = ctx.createRadialGradient(x, y, 0, x, y, size * 3.2);
  halo.addColorStop(0, tint(colour, 0.6 * strength, 0.3, palette));
  halo.addColorStop(1, tint(colour, 0, 0, palette));
  ctx.fillStyle = halo;
  ctx.beginPath();
  ctx.arc(x, y, size * 3.2, 0, 2 * Math.PI);
  ctx.fill();
  ctx.fillStyle = tint(colour, 0.9 * strength, 0.75, palette);
  ctx.beginPath();
  ctx.arc(x, y, size, 0, 2 * Math.PI);
  ctx.fill();
}

const starSize = (star: Star, scale: number): number => (1.6 + 4.2 * star.size) * scale;

const sum = (values: readonly number[]): number => values.reduce((all, v) => all + v, 0);

function colourAt(look: Look, at: number): number {
  return look.colour.length > 0 ? sample(look.colour, at / look.stepS) : 0.55;
}

/** A curve between its points; nothing beyond either end. */
function sample(curve: Float32Array, place: number): number {
  if (place < 0 || place > curve.length - 1) return 0;
  const i = Math.floor(place);
  const from = curve[i] ?? 0;
  return from + ((curve[i + 1] ?? from) - from) * (place - i);
}

/** All of a piece in one row, `lit` as it is once it has been heard. */
export function drawBars(
  ctx: CanvasRenderingContext2D,
  { width, top, height }: { width: number; top: number; height: number },
  bars: readonly Bar[],
  palette: Palette,
  lit: boolean,
): void {
  const each = width / Math.max(1, bars.length);
  bars.forEach(({ height: loud, colour }, i) => {
    // Where a part rests there is nothing, and not a row of dots.
    if (loud < 0.01) return;
    const tall = Math.max(1.5, loud * height);
    ctx.fillStyle = tint(colour, lit ? 1 : 0.38, lit ? 0.15 : 0, palette);
    ctx.beginPath();
    ctx.roundRect(i * each + each * 0.2, top + (height - tall) / 2, each * 0.6, tall, each * 0.3);
    ctx.fill();
  });
}
