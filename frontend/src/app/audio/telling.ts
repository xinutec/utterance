/**
 * The recording a part is made from, told along with it, at the pace it goes and on the
 * same clock as its notes.
 *
 * It is played as it is, a stretch at a time. Where that gets ahead of the music or falls
 * behind, it goes on from elsewhere: from the place near where it should be that sounds most
 * like going on. So a voice keeps its pitch however time is bent, and keeps to the beat.
 */

import type { Part } from "../models";
import { type Playing, throughAt } from "./music";
import { SAMPLE_RATE, type Telling, type Told } from "./performance";
import { decodePcm } from "./wav";

/** Seconds a recording may be ahead of the music or behind it: below what anybody hears as late. */
const ASTRAY_S = 0.024;

/** How far about the place for it is looked: farther than one turn of a low voice. */
const ABOUT_S = 0.008;

/** How much of it is compared. */
const LIKE_S = 0.014;

/** Seconds in which one stretch gives way to the next. */
const FADE_S = 0.01;

/** How closely it is looked when a stretch has to end, and how far ahead for which way it goes. */
const LOOK_S = 0.005;
const WAY_S = 0.05;

/** A stretch of a recording as it is: when it is heard, and from where in the recording on. */
export interface Stretch {
  readonly at: number;
  readonly from: number;
  readonly lasts: number;
}

/** Cuts a recording into stretches. */
export class Splicer {
  private from: number;

  /** From moment `at` to moment `until`, given `where` it should be at a moment. All in seconds. */
  constructor(
    private readonly samples: Float32Array,
    private readonly rate: number,
    private readonly where: (at: number) => number,
    private at: number,
    private readonly until: number,
  ) {
    this.from = Math.max(0, where(at));
  }

  /** When the next stretch begins. */
  get next(): number {
    return this.at;
  }

  get over(): boolean {
    return this.at >= this.until;
  }

  /** The next stretch: as long as it keeps near enough to where it should be. */
  cut(): Stretch {
    const { at, from, until } = this;
    let lasts = LOOK_S;
    const astray = (s: number): number => from + s - this.where(at + s);
    while (at + lasts < until && Math.abs(astray(lasts + LOOK_S)) <= ASTRAY_S) lasts += LOOK_S;
    lasts = Math.min(lasts, until - at);
    this.at = at + lasts;
    // To where it takes longest to go astray again: ahead where it falls behind.
    const there = this.where(this.at);
    const quick = this.where(this.at + WAY_S) - there > WAY_S;
    const aim = there + (quick ? 1 : -1) * (ASTRAY_S - ABOUT_S);
    this.from = this.alike(from + lasts, aim);
    return { at, from, lasts };
  }

  /** The place about `aim` from which on it sounds most as it does from `like` on. */
  private alike(like: number, aim: number): number {
    const index = (s: number): number => Math.round(s * this.rate);
    const [about, count] = [index(ABOUT_S), index(LIKE_S)];
    const model = this.samples.subarray(Math.max(0, index(like)), Math.max(0, index(like)) + count);
    const middle = Math.max(0, index(aim));
    const likeness = (place: number): number => {
      if (place < 0) return -Infinity;
      let [both, power] = [0, 1e-9];
      for (let i = 0; i < model.length; i += 2) {
        const x = this.samples[place + i] ?? 0;
        both += x * (model[i] ?? 0);
        power += x * x;
      }
      return both / Math.sqrt(power);
    };
    const best = (places: number[]): number =>
      places.reduce((best, place) => (likeness(place) > likeness(best) ? place : best), middle);
    const rough = best(Array.from({ length: Math.floor((2 * about) / 4) + 1 }, (_, i) => middle - about + 4 * i));
    return best(Array.from({ length: 7 }, (_, i) => rough - 3 + i).concat(rough)) / this.rate;
  }
}

/** One time through a recording. */
class Retelling implements Telling {
  private readonly exit: GainNode;
  private readonly sources = new Set<AudioBufferSourceNode>();
  private readonly splicer: Splicer;

  constructor(
    private readonly sound: AudioBuffer,
    out: AudioNode,
    gain: number,
    where: (at: number) => number,
    private readonly origin: number,
    at: number,
    lasts: number,
  ) {
    this.exit = new GainNode(out.context, { gain });
    this.exit.connect(out);
    this.splicer = new Splicer(sound.getChannelData(0), sound.sampleRate, where, at - origin, lasts);
  }

  get over(): boolean {
    return this.splicer.over && this.sources.size === 0;
  }

  schedule(until: number): void {
    while (!this.splicer.over && this.origin + this.splicer.next < until) this.play(this.splicer.cut());
  }

  leave(at: number, fadeS: number): void {
    this.exit.gain.setValueAtTime(this.exit.gain.value, at);
    this.exit.gain.linearRampToValueAtTime(0, at + fadeS);
    for (const source of this.sources) source.stop(at + fadeS);
  }

  private play({ at, from, lasts }: Stretch): void {
    const { context } = this.exit;
    const begins = this.origin + at;
    const level = new GainNode(context, { gain: 0 });
    level.gain.setValueAtTime(0, begins);
    level.gain.linearRampToValueAtTime(1, begins + FADE_S);
    level.gain.setValueAtTime(1, begins + Math.max(FADE_S, lasts));
    level.gain.linearRampToValueAtTime(0, begins + Math.max(FADE_S, lasts) + FADE_S);
    const source = new AudioBufferSourceNode(context, { buffer: this.sound });
    source.connect(level).connect(this.exit);
    this.sources.add(source);
    source.onended = () => {
      this.sources.delete(source);
      level.disconnect();
    };
    source.start(begins, from, Math.max(FADE_S, lasts) + FADE_S);
  }
}

/** The recordings there are to tell, each fetched when it is first wanted. */
export class Recordings {
  /** By take; nothing while it is on its way. */
  private readonly sounds = new Map<string, AudioBuffer | null>();
  private readonly told = new WeakMap<Part, Told>();

  /** `came` hears of every one that has arrived. */
  constructor(
    private readonly context: BaseAudioContext,
    private readonly urlOf: (take: string) => string,
    private readonly came: () => void,
  ) {}

  /** What a part is made from, once it is here. */
  of({ part, take }: Playing): Told | null {
    const held = this.told.get(part);
    if (held) return held;
    const sound = this.sounds.get(take);
    if (sound === undefined) void this.fetch(take);
    if (!sound) return null;
    const told: Told = {
      begin: (out, plays, origin, at) => {
        const lasts = part.plays.arrangements[plays]?.durationS ?? 0;
        const where = (seconds: number): number => sound.duration * throughAt(part, plays, seconds);
        return new Retelling(sound, out, part.voiceGain, where, origin, at, lasts);
      },
    };
    this.told.set(part, told);
    return told;
  }

  private async fetch(take: string): Promise<void> {
    this.sounds.set(take, null);
    try {
      // dev-lint: allow-late-reply each has a take of its own to go under, and is asked for once
      const response = await fetch(this.urlOf(take));
      if (!response.ok) throw new Error(`the recording answered ${response.status}`);
      const [samples] = decodePcm(await response.arrayBuffer());
      if (!samples?.length) throw new Error("there is nothing in the recording");
      const sound = this.context.createBuffer(1, samples.length, SAMPLE_RATE);
      sound.copyToChannel(samples, 0);
      this.sounds.set(take, sound);
      this.came();
    } catch {
      // The music goes on without it, and whoever plays again asks again.
      this.sounds.delete(take);
    }
  }
}
