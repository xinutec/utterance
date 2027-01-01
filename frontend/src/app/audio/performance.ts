/**
 * Arrangements performed live, by the browser's own oscillators.
 *
 * `utterance-realisation/src/perform.rs` plays the same ones into a file, and the two
 * must sound alike: whatever shapes the sound is settled in the arrangement, and nothing
 * is decided here. `e2e/performance.spec.ts` compares them.
 */

import type { Arrangement, Burst, Chorus, Line, Loop, Strike } from "../models";

/** The rate arrangements are worked out for, and so the rate to perform them at. */
export const SAMPLE_RATE = 44_100;

/** How long a struck tone takes to speak: one switched on mid-cycle clicks. */
const ATTACK_S = 0.006;

/** Fade at both ends of a consonant. */
const BURST_FADE_S = 0.008;

/** Level from which peaks are rounded off instead of cut. */
const KNEE = 0.8;

/** Seconds of noise before it comes round again: too long to hear it return. */
const NOISE_S = 5;

/** Points of a struck tone's change of colour: straight lines between. */
const COLOUR_POINTS = 16;

/** What every performance in one audio context shares. */
export interface Hall {
  readonly ctx: BaseAudioContext;
  /** Where the notes themselves go, and where they go to ring. */
  readonly notes: AudioNode;
  readonly room: AudioNode;
  /** Where the recordings go that are told along with them. */
  readonly voice: AudioNode;
  readonly noise: AudioBuffer;
}

/**
 * Build the hall around `out`. `echoes` is how the room answers a click, one channel
 * an ear, at whatever level it was sent.
 */
export function openHall(
  ctx: BaseAudioContext,
  echoes: readonly Float32Array<ArrayBuffer>[],
  out: AudioNode,
  voice = out,
): Hall {
  const knee = new WaveShaperNode(ctx, { curve: kneeCurve() });
  knee.connect(out);
  const room = new ConvolverNode(ctx, { disableNormalization: true, buffer: unitEnergy(ctx, echoes) });
  room.connect(knee);
  return { ctx, notes: knee, room, voice, noise: whiteNoise(ctx) };
}

/** A piece being performed, from the moment it is made until it is told to leave. */
export class Performance {
  /** Context time at which the piece would have begun. */
  readonly origin: number;
  /** What everything here goes through, and its way out: two, so that leaving never has to undo an arrival half done. */
  private readonly arrival: GainNode;
  private readonly exit: GainNode;
  private readonly waves: readonly PeriodicWave[];
  private readonly sources = new Set<AudioScheduledSourceNode>();
  /** The first strike and burst not yet put on. */
  private strike = 0;
  private burst = 0;

  /** Begin at context time `at`, `from` seconds into the piece, over `fadeS`. */
  constructor(
    private readonly hall: Hall,
    private readonly piece: Arrangement,
    private readonly at: number,
    from: number,
    fadeS: number,
  ) {
    const { ctx } = hall;
    // On a point of the chorus's curves, so they carry on where the points are.
    const step = piece.chorus?.stepS ?? 0;
    const point = step > 0 ? Math.round(from / step) : 0;
    this.origin = at - (step > 0 ? point * step : from);

    this.arrival = new GainNode(ctx, { gain: fadeS > 0 ? 0 : 1 });
    if (fadeS > 0) {
      this.arrival.gain.setValueAtTime(0, at);
      this.arrival.gain.linearRampToValueAtTime(1, at + fadeS);
    }
    this.exit = new GainNode(ctx);
    this.arrival.connect(this.exit);
    this.exit.connect(this.level(piece.dry)).connect(hall.notes);
    this.exit.connect(this.level(piece.wet)).connect(hall.room);

    this.waves = piece.waves.map((wave) => periodicWave(ctx, wave, piece.phases));
    if (piece.chorus) this.sing(piece.chorus, point);
  }

  /**
   * Put on every strike and burst that begins before context time `until`. A piece
   * has hundreds, and most of them are minutes away.
   */
  schedule(until: number): void {
    const { strikes, bursts } = this.piece;
    const due = (startS: number): boolean => this.origin + startS < until;
    for (let next = strikes[this.strike]; next && due(next.startS); next = strikes[this.strike]) {
      this.ring(next);
      this.strike += 1;
    }
    for (let next = bursts[this.burst]; next && due(next.startS); next = bursts[this.burst]) {
      this.hiss(next);
      this.burst += 1;
    }
  }

  /** Whether there is nothing more to come, and nothing left sounding. */
  get over(): boolean {
    const { strikes, bursts } = this.piece;
    return this.strike >= strikes.length && this.burst >= bursts.length && this.sources.size === 0;
  }

  /** Fade out from context time `at`, and stop. What the room still holds rings on. */
  leave(at: number, fadeS: number): void {
    this.exit.gain.setValueAtTime(1, at);
    this.exit.gain.linearRampToValueAtTime(0, at + fadeS);
    for (const source of this.sources) source.stop(at + fadeS);
  }

  /** A gain that goes as `curve` does from the beginning of the piece to its end, and stays there. */
  private level(curve: readonly number[]): GainNode {
    const { ctx } = this.hall;
    const { durationS } = this.piece;
    const gone = this.at - this.origin;
    const gain = new GainNode(ctx, { gain: atShare(curve, gone / durationS) });
    const lasts = durationS - gone;
    if (curve.length > 1 && lasts > 0) {
      const points = curve.map((_, i) => atShare(curve, (gone + (lasts * i) / (curve.length - 1)) / durationS));
      gain.gain.setValueCurveAtTime(points, this.at, lasts);
    }
    return gain;
  }

  private sing(chorus: Chorus, point: number): void {
    const last = chorus.colour.length - 1;
    if (point >= last) return;
    const lasts = (last - point) * chorus.stepS;
    const curve = (values: readonly number[]): Float32Array<ArrayBuffer> =>
      Float32Array.from(values.slice(point));
    const colour = curve(chorus.colour);
    const shares = this.waves.map((_, w) => colour.map((c) => share(c, w, this.waves.length)));

    for (const line of chorus.lines) {
      const gain = curve(line.gain);
      if (!gain.some((g) => g > 0)) continue;
      this.voice(line, curve(line.hz), gain, shares, lasts);
    }
    if (chorus.breath) {
      const { hz, q, gain } = chorus.breath;
      this.filtered(
        this.at,
        lasts,
        q,
        0,
        (centre) => centre.setValueCurveAtTime(curve(hz), this.at, lasts),
        (level) => level.setValueCurveAtTime(curve(gain), this.at, lasts),
      );
    }
  }

  /** One voice of the chorus: an oscillator for each wave it passes through. */
  private voice(
    line: Line,
    hz: Float32Array<ArrayBuffer>,
    gain: Float32Array<ArrayBuffer>,
    shares: readonly Float32Array<ArrayBuffer>[],
    lasts: number,
  ): void {
    const { ctx } = this.hall;
    const level = new GainNode(ctx, { gain: 0 });
    level.gain.setValueCurveAtTime(gain, this.at, lasts);
    level.connect(new StereoPannerNode(ctx, { pan: line.pan })).connect(this.arrival);
    this.waves.forEach((periodicWave, w) => {
      const share = shares[w];
      if (!share?.some((s) => s > 0)) return;
      const tone = new OscillatorNode(ctx, { type: "custom", periodicWave });
      tone.frequency.setValueCurveAtTime(hz, this.at, lasts);
      const mix = new GainNode(ctx, { gain: 0 });
      mix.gain.setValueCurveAtTime(share, this.at, lasts);
      tone.connect(mix).connect(level);
      this.start(tone, this.at, lasts);
    });
  }

  /** One struck tone, or what is left of it if it began before the performance. */
  private ring(strike: Strike): void {
    const { ctx } = this.hall;
    const start = Math.max(this.origin + strike.startS, this.at);
    const gone = (start - this.origin - strike.startS) / strike.ringS;
    if (gone >= 1) return;
    const lasts = strike.ringS * (1 - gone);
    // 60 dB over the whole of it, whenever it is looked at.
    const left = (afterS: number): number => strike.gain * 0.001 ** (gone + afterS / strike.ringS);

    const level = new GainNode(ctx, { gain: 0 });
    level.gain.setValueAtTime(0, start);
    level.gain.linearRampToValueAtTime(left(ATTACK_S), start + ATTACK_S);
    level.gain.exponentialRampToValueAtTime(left(lasts), start + Math.max(lasts, 2 * ATTACK_S));
    level.connect(new StereoPannerNode(ctx, { pan: strike.pan })).connect(this.arrival);

    const [struck, end] = strike.colour;
    const colours = Array.from(
      { length: COLOUR_POINTS },
      (_, i) => struck + (end - struck) * (gone + ((1 - gone) * i) / (COLOUR_POINTS - 1)),
    );
    this.waves.forEach((periodicWave, w) => {
      const shares = Float32Array.from(colours, (c) => share(c, w, this.waves.length));
      if (!shares.some((s) => s > 0)) return;
      const tone = new OscillatorNode(ctx, { type: "custom", periodicWave, frequency: strike.hz });
      const mix = new GainNode(ctx, { gain: 0 });
      mix.gain.setValueCurveAtTime(shares, start, lasts);
      tone.connect(mix).connect(level);
      this.start(tone, start, lasts);
    });
  }

  /** One consonant, unless it is over already. */
  private hiss(burst: Burst): void {
    const start = Math.max(this.origin + burst.startS, this.at);
    const lasts = this.origin + burst.startS + burst.durationS - start;
    const fade = Math.min(BURST_FADE_S, lasts / 2);
    if (fade <= 0) return;
    this.filtered(
      start,
      lasts,
      burst.q,
      burst.pan,
      (centre) => centre.setValueAtTime(burst.hz, start),
      (level) => {
        level.setValueAtTime(0, start);
        level.linearRampToValueAtTime(burst.gain, start + fade);
        level.setValueAtTime(burst.gain, start + lasts - fade);
        return level.linearRampToValueAtTime(0, start + lasts);
      },
    );
  }

  /** Noise through a band twice: `centre` and `level` say where and how loud. */
  private filtered(
    start: number,
    lasts: number,
    q: number,
    pan: number,
    centre: (hz: AudioParam) => AudioParam,
    level: (gain: AudioParam) => AudioParam,
  ): void {
    const { ctx, noise } = this.hall;
    const source = new AudioBufferSourceNode(ctx, { buffer: noise, loop: true });
    const passes = [0, 1].map(() => new BiquadFilterNode(ctx, { type: "bandpass", Q: q }));
    for (const pass of passes) centre(pass.frequency);
    const gain = new GainNode(ctx, { gain: 0 });
    level(gain.gain);
    const [first, second] = passes;
    if (!first || !second) return;
    source.connect(first).connect(second).connect(gain);
    gain.connect(new StereoPannerNode(ctx, { pan })).connect(this.arrival);
    // From somewhere else in the noise each time, or every consonant is one.
    this.start(source, start, lasts, (start * 1.618) % NOISE_S);
  }

  private start(source: OscillatorNode | AudioBufferSourceNode, at: number, lasts: number, from = 0): void {
    this.sources.add(source);
    source.onended = () => {
      this.sources.delete(source);
      source.disconnect();
    };
    if (source instanceof AudioBufferSourceNode) source.start(at, from);
    else source.start(at);
    source.stop(at + lasts);
  }
}

/** A recording that can be told along with the rounds of a part. */
export interface Told {
  /** Begin at context time `at` with the one that goes with an arrangement, which began at `origin`. */
  begin(out: AudioNode, plays: number, origin: number, at: number): Telling;
}

/** One time through a recording. */
export interface Telling {
  /** Put on everything that begins before context time `until`. */
  schedule(until: number): void;
  leave(at: number, fadeS: number): void;
  readonly over: boolean;
}

/** What one part plays, and how loud: silent at 0. */
export interface Voice {
  readonly plays: Loop;
  readonly gain: number;
}

/** How quickly a part gets louder or softer under a hand, as a time constant. */
const BALANCE_S = 0.03;

/** Once through a whole piece: every part of it on one clock. */
export class Ensemble {
  /** Context time at which the piece would have begun. */
  readonly origin: number;
  private seats: readonly Seat[] = [];

  /** Begin at context time `at`, `from` seconds into the piece, over `fadeS`. */
  constructor(
    private readonly hall: Hall,
    voices: readonly Voice[],
    at: number,
    from: number,
    fadeS: number,
  ) {
    this.origin = at - from;
    this.play(voices, at, fadeS);
  }

  /** Whether every part has played its last. */
  get over(): boolean {
    return this.seats.every((seat) => seat.over);
  }

  /** How far into the piece context time `now` is. */
  position(now: number): number {
    return now - this.origin;
  }

  /** Have these sound from context time `at` on, and nothing else. What sounds already goes on. */
  play(voices: readonly Voice[], at: number, fadeS: number): void {
    const leaving = [...this.seats];
    this.seats = voices
      .filter((voice) => voice.gain > 0)
      .map(({ plays, gain }) => {
        const held = leaving.findIndex((seat) => seat.plays === plays);
        const [seat] = held < 0 ? [] : leaving.splice(held, 1);
        seat?.balance(gain, at);
        return seat ?? new Seat(this.hall, plays, gain, this.origin, at, fadeS);
      });
    for (const seat of leaving) seat.leave(at, fadeS);
  }

  /** Have the recordings told along from context time `at` on: for each part its own, or none. */
  tell(told: (plays: Loop) => Told | null, at: number): void {
    for (const seat of this.seats) seat.tell(told(seat.plays), at);
  }

  /** Put on everything that begins before context time `until`. */
  schedule(until: number): void {
    for (const seat of this.seats) seat.schedule(until);
  }

  leave(at: number, fadeS: number): void {
    for (const seat of this.seats) seat.leave(at, fadeS);
  }
}

/** One part of an ensemble, which plays its rounds one after another. */
class Seat {
  private readonly hall: Hall;
  /** Its own way to the notes and to the room, for how loud it is. */
  private readonly ways: readonly GainNode[];
  /** The first round not yet begun. */
  private next = 0;
  private readonly rounds = new Set<Performance>();
  /** The recording told along with it, if any is, since when, and the rounds of it by which they are. */
  private told: Told | null = null;
  private since = 0;
  private readonly tellings = new Map<number, Telling>();

  constructor(
    hall: Hall,
    readonly plays: Loop,
    gain: number,
    private readonly origin: number,
    private readonly at: number,
    private readonly fadeS: number,
  ) {
    const own = (way: AudioNode): GainNode => {
      const node = new GainNode(hall.ctx, { gain });
      node.connect(way);
      return node;
    };
    const [notes, room, voice] = [own(hall.notes), own(hall.room), own(hall.voice)];
    this.ways = [notes, room, voice];
    this.hall = { ...hall, notes, room, voice };
  }

  get over(): boolean {
    const told = [...this.tellings.values()].every((telling) => telling.over);
    return told && this.next >= this.plays.rounds.length && this.rounds.size === 0;
  }

  tell(told: Told | null, at: number): void {
    if (told === this.told) return;
    for (const telling of this.tellings.values()) telling.leave(at, BALANCE_S);
    this.tellings.clear();
    [this.told, this.since] = [told, at];
  }

  balance(gain: number, at: number): void {
    for (const way of this.ways) way.gain.setTargetAtTime(gain, at, BALANCE_S);
  }

  schedule(until: number): void {
    const { rounds, arrangements } = this.plays;
    for (let round = rounds[this.next]; round; round = rounds[this.next]) {
      const begins = this.origin + round.startS;
      if (begins >= until) break;
      this.next += 1;
      const arrangement = arrangements[round.plays];
      // Over before this began.
      if (!arrangement || begins + arrangement.durationS <= this.at) continue;
      const late = Math.max(0, this.at - begins);
      const fadeS = late > 0 ? this.fadeS : 0;
      this.rounds.add(new Performance(this.hall, arrangement, begins + late, late, fadeS));
    }
    for (const round of this.rounds) {
      round.schedule(until);
      if (round.over) this.rounds.delete(round);
    }
    rounds.forEach((round, i) => {
      const begins = this.origin + round.startS;
      const at = Math.max(begins, this.at, this.since);
      const ends = begins + (arrangements[round.plays]?.durationS ?? 0);
      if (!this.told || begins >= until || at >= ends) return;
      const telling = this.tellings.get(i) ?? this.told.begin(this.hall.voice, round.plays, begins, at);
      this.tellings.set(i, telling);
      telling.schedule(until);
    });
  }

  leave(at: number, fadeS: number): void {
    for (const round of [...this.rounds, ...this.tellings.values()]) round.leave(at, fadeS);
  }
}

/** Where a curve is that is spread evenly, a `share` of the way through; a single point is the same throughout. */
function atShare(curve: readonly number[], share: number): number {
  const place = Math.min(1, Math.max(0, share || 0)) * (curve.length - 1);
  const [from = 0, to = from] = curve.slice(Math.floor(place), Math.floor(place) + 2);
  return from + (to - from) * (place % 1);
}

/** How much of wave `w` of `count` sounds at a colour: the two either side, blended. */
function share(colour: number, w: number, count: number): number {
  const place = Math.min(1, Math.max(0, colour)) * (count - 1);
  return Math.max(0, 1 - Math.abs(place - w));
}

/** A tone of these harmonics, each starting `phases` turns in. */
function periodicWave(ctx: BaseAudioContext, wave: readonly number[], phases: readonly number[]): PeriodicWave {
  // Counted from the fundamental at 1; at 0 is the offset, of which there is none.
  const real = new Float32Array(wave.length + 1);
  const imag = new Float32Array(wave.length + 1);
  wave.forEach((amplitude, k) => {
    const turn = 2 * Math.PI * (phases[k] ?? 0);
    real[k + 1] = amplitude * Math.sin(turn);
    imag[k + 1] = amplitude * Math.cos(turn);
  });
  return new PeriodicWave(ctx, { real, imag, disableNormalization: true });
}

/** Straight through below the knee, then ever more reluctantly toward full scale. */
function kneeCurve(): Float32Array<ArrayBuffer> {
  const points = 2049;
  return Float32Array.from({ length: points }, (_, i) => {
    const x = (2 * i) / (points - 1) - 1;
    const size = Math.abs(x);
    if (size <= KNEE) return x;
    return Math.sign(x) * (KNEE + (1 - KNEE) * Math.tanh((size - KNEE) / (1 - KNEE)));
  });
}

/** The echoes with an energy of one in each ear, which is what `wet` is a gain on. */
function unitEnergy(ctx: BaseAudioContext, echoes: readonly Float32Array<ArrayBuffer>[]): AudioBuffer {
  const out = ctx.createBuffer(echoes.length, Math.max(1, echoes[0]?.length ?? 0), SAMPLE_RATE);
  echoes.forEach((samples, ear) => {
    const energy = samples.reduce((sum, x) => sum + x * x, 0);
    out.copyToChannel(
      samples.map((x) => x / Math.sqrt(energy || 1)),
      ear,
    );
  });
  return out;
}

function whiteNoise(ctx: BaseAudioContext): AudioBuffer {
  const buffer = ctx.createBuffer(1, NOISE_S * ctx.sampleRate, ctx.sampleRate);
  const samples = buffer.getChannelData(0);
  for (let i = 0; i < samples.length; i++) samples[i] = 2 * Math.random() - 1;
  return buffer;
}
