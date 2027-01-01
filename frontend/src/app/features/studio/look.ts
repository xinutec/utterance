/**
 * What a piece looks like: worked out once when it arrives, so that drawing it sixty
 * times a second is only drawing.
 *
 * Height is pitch, thickness loudness, and colour the colour of the tone, dark to
 * bright: each part in colours of its own. Everything on the stage is something that
 * sounds.
 */

import { throughAt } from "../../audio/music";
import type { Arrangement, Part } from "../../models";

/** The colours tones go through from the darkest to the brightest, as red, green and blue. */
export type Palette = readonly (readonly [number, number, number])[];

/** One for each part, and round again for more. */
const PALETTES: readonly [Palette, ...Palette[]] = [
  [
    [74, 72, 255],
    [150, 70, 255],
    [255, 82, 160],
    [255, 182, 92],
  ],
  [
    [0, 104, 170],
    [0, 176, 176],
    [84, 220, 140],
    [226, 240, 120],
  ],
  [
    [176, 40, 40],
    [240, 90, 50],
    [255, 160, 60],
    [255, 226, 150],
  ],
  [
    [36, 92, 230],
    [56, 156, 255],
    [120, 212, 255],
    [214, 244, 255],
  ],
  [
    [150, 24, 140],
    [220, 56, 190],
    [255, 124, 210],
    [255, 204, 232],
  ],
];

export function paletteOf(part: number): Palette {
  return PALETTES[part % PALETTES.length] ?? PALETTES[0];
}

/** The one colour that stands for a part off the stage. */
export function colourOf(part: number): string {
  return tint(0.6, 1, 0, paletteOf(part));
}

/** Bars the whole piece is drawn in, along the bottom. */
const BARS = 160;

/** Room above and below the notes, in octaves. */
const MARGIN = 0.3;

/** Share of a voice's points left out of view at either end, or one stray frame would flatten all the rest. */
const STRAY = 0.02;

/** One voice, with a value for every point of the chorus. */
interface Ribbon {
  /** Pitch in octaves, as the logarithm of hertz. */
  readonly pitch: Float32Array;
  /** Loudness, 0..1. */
  readonly width: Float32Array;
}

/** Once through a part. */
export interface Look {
  readonly palette: Palette;
  readonly durationS: number;
  readonly stepS: number;
  readonly ribbons: readonly Ribbon[];
  /** Colour of the tone, and how much of it is breath, at every point. */
  readonly colour: Float32Array;
  readonly breath: Float32Array;
  readonly strikes: readonly Star[];
  readonly sparks: readonly Spark[];
  /** The speaker's own melody in octaves, spread over so many seconds; NaN where there is none. */
  readonly melody: Float32Array;
  readonly melodyS: number;
  /** Whether it is the first part's, which stands out. */
  readonly leads: boolean;
  /** The lowest and highest pitch there is to show. */
  readonly low: number;
  readonly high: number;
}

/** One of the bars a whole piece is drawn in: how loud, and which colour. */
export interface Bar {
  readonly height: number;
  readonly colour: number;
}

/**
 * One part of a piece. Its rounds differ only in their notes and are looked at as they come
 * into view, unless it goes its way over the map: then each is another.
 */
export class PartLook {
  /** All of the piece in a row, what the part does in it. */
  readonly bars: readonly Bar[];
  readonly low: number;
  readonly high: number;
  readonly palette: Palette;
  private readonly seen = new Map<number, Look>();

  constructor(
    readonly part: Part,
    /** Which of the parts it is, by which it has its colours. */
    readonly place: number,
  ) {
    this.palette = paletteOf(place);
    const goes = part.through.some((looks) => looks.length > 0);
    const seen = (goes ? part.plays.arrangements.map((_, i) => this.round(i)) : [this.round(0)]).filter((l) => l !== null);
    this.low = Math.min(...seen.map((l) => l.low));
    this.high = Math.max(...seen.map((l) => l.high));
    this.bars = bars(part, (plays) => seen[goes ? plays : 0]);
  }

  /** How one of its arrangements looks. */
  round(plays: number): Look | null {
    const arrangement = this.part.plays.arrangements[plays];
    if (!arrangement) return null;
    const held = this.seen.get(plays) ?? look(arrangement, this.melody(plays), this.place);
    this.seen.set(plays, held);
    return held;
  }

  /** The speaker's melody as it goes by in one of them: slower where that is slower. */
  private melody(plays: number): Pick<Part, "melody" | "roundS"> {
    const { melody, through, roundS, plays: loop } = this.part;
    const lasts = loop.arrangements[plays]?.durationS;
    if (!through[plays]?.length || !lasts) return { melody, roundS };
    const at = (i: number): number => throughAt(this.part, plays, ((i + 0.5) * lasts) / melody.length);
    return { roundS: lasts, melody: melody.map((_, i) => melody[Math.floor(at(i) * melody.length)] ?? null) };
  }
}

/** One struck note. */
export interface Star {
  readonly at: number;
  readonly rings: number;
  readonly pitch: number;
  readonly size: number;
  readonly colour: number;
}

/** One consonant: `height` is where its hiss lies, 0 dull to 1 sharp. */
export interface Spark {
  readonly at: number;
  readonly lasts: number;
  readonly height: number;
  readonly strength: number;
}

export function look(
  { chorus, strikes, bursts, durationS }: Arrangement,
  { melody, roundS }: Pick<Part, "melody" | "roundS">,
  place = 0,
): Look {
  const loudest = peak((chorus?.lines ?? []).map((l) => peak(l.gain)));
  const ribbons = (chorus?.lines ?? []).map((line) => ({
    pitch: Float32Array.from(line.hz, Math.log2),
    // Near how loud it seems: a tenth of the amplitude is about half as loud.
    width: Float32Array.from(line.gain, (g) => (g / loudest) ** 0.6),
  }));
  const strongest = peak(chorus?.breath?.gain ?? []);
  const hiss = peak(bursts.map((b) => b.gain));
  const struck = peak(strikes.map((s) => s.gain));
  const line = Float32Array.from(melody, (hz) => (hz === null ? NaN : Math.log2(hz)));

  // Each kind of thing by itself: a few bells among thousands of points of a voice
  // would count for nothing.
  const reaches = [
    ...ribbons.map((ribbon) => {
      const widths = sampled(ribbon.width);
      return reach(sampled(ribbon.pitch).filter((_, i) => (widths[i] ?? 0) > 0.1), STRAY);
    }),
    reach(strikes.map((s) => Math.log2(s.hz)), 0),
    reach(sampled(line).filter((p) => !Number.isNaN(p)), STRAY),
  ].filter((r) => r !== null);
  const low = Math.min(...reaches.map((r) => r.low), 9);
  const high = Math.max(...reaches.map((r) => r.high), low + 1);

  return {
    palette: paletteOf(place),
    leads: place === 0,
    durationS,
    stepS: chorus?.stepS ?? 1,
    ribbons,
    colour: Float32Array.from(chorus?.colour ?? []),
    breath: Float32Array.from(chorus?.breath?.gain ?? [], (g) => g / strongest),
    strikes: strikes.map((s) => ({
      at: s.startS,
      rings: s.ringS,
      pitch: Math.log2(s.hz),
      size: Math.sqrt(s.gain / struck),
      colour: s.colour[0],
    })),
    sparks: bursts.map((b) => ({
      at: b.startS,
      lasts: b.durationS,
      height: Math.min(1, Math.max(0, Math.log2(b.hz / 1200) / 3)),
      strength: Math.sqrt(b.gain / hiss),
    })),
    melody: line,
    melodyS: roundS,
    low: low - MARGIN,
    high: high + MARGIN,
  };
}

/** All of a piece in a row of bars, given how each of its arrangements looks. */
function bars({ durationS, plays }: Part, looks: (plays: number) => Look | undefined): Bar[] {
  const each = durationS / BARS;
  const raw = Array.from({ length: BARS }, (_, i) => {
    const round = plays.rounds.filter(({ startS }) => startS <= (i + 0.5) * each).at(-1);
    const at = (i + 0.5) * each - (round?.startS ?? Infinity);
    const look = looks(round?.plays ?? 0);
    if (!look) return { height: 0, colour: 0.6 };
    const point = Math.round(at / look.stepS);
    const sung = look.ribbons.reduce((sum, r) => sum + (r.width[point] ?? 0), 0);
    const ringing = look.strikes.reduce((sum, s) => {
      const age = at - s.at;
      return age < 0 ? sum : sum + s.size * Math.exp((-4 * age) / s.rings);
    }, 0);
    return { height: sung + ringing, colour: look.colour[point] ?? 0.6 };
  });
  // Against its own loudest, or speech would be a row of dots.
  const tallest = peak(raw.map((bar) => bar.height));
  return raw.map((bar) => ({ ...bar, height: Math.sqrt(bar.height / tallest) }));
}

/** The lowest and highest of some values, but for a share of `stray` ones; nothing of none. */
function reach(values: number[], stray: number): { low: number; high: number } | null {
  const sorted = values.sort((a, b) => a - b);
  const out = Math.floor(sorted.length * stray);
  const [low, high] = [sorted[out], sorted[sorted.length - 1 - out]];
  return low === undefined || high === undefined ? null : { low, high };
}

/** A few hundred values of many. */
function sampled(values: Float32Array): number[] {
  const every = Math.max(1, Math.floor(values.length / 400));
  return Array.from({ length: Math.ceil(values.length / every) }, (_, i) => values[i * every] ?? NaN);
}

/** The largest of many: `Math.max` cannot be handed a hundred thousand arguments. */
function peak(values: Iterable<number>): number {
  let most = 1e-6;
  for (const value of values) most = Math.max(most, value);
  return most;
}

/** The colour of a tone, `light` of the way to white, as CSS. */
export function tint(colour: number, alpha: number, light = 0, palette = paletteOf(0)): string {
  const place = Math.min(1, Math.max(0, colour)) * (palette.length - 1);
  const [from, to] = [palette[Math.floor(place)], palette[Math.ceil(place)]];
  if (!from || !to) return "transparent";
  const mix = (i: 0 | 1 | 2): number => {
    const tone = from[i] + (to[i] - from[i]) * (place % 1);
    return Math.round(tone + (255 - tone) * light);
  };
  return `rgb(${mix(0)} ${mix(1)} ${mix(2)} / ${alpha.toFixed(3)})`;
}
