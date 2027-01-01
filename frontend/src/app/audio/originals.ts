/**
 * The recordings that the parts of a piece are made from, each kept at the same moment as
 * its part. At another pace one is stretched, not transposed: browsers keep a voice's
 * pitch.
 */

import { type Playing, roundAt, throughAt } from "./music";

/** How far a recording may slip from its part before it is put back. */
const SLIP_S = 0.12;

/**
 * On a path its pace changes all the time, and some browsers hesitate at every change and
 * every time it is put back. So there it is read over this long, one that differs by less
 * than this share is the same, and it may slip further.
 */
const READ_S = 1;
const SAME_PACE = 0.08;
const PATH_SLIP_S = 0.25;

/** Beyond these a browser refuses, and nobody would call it a voice. */
const SLOWEST = 0.25;
const FASTEST = 4;

interface Original {
  readonly sound: HTMLAudioElement;
  readonly level: GainNode;
}

export class Originals {
  private readonly held: Original[] = [];

  constructor(
    private readonly out: AudioNode,
    private readonly urlOf: (take: string) => string,
  ) {}

  /** Have those of these parts sound that are playing at this moment of the piece. */
  follow(parts: readonly Playing[], at: number): void {
    this.rest(parts.length);
    parts.forEach(({ part, take, gain }, i) => {
      const round = gain > 0 ? roundAt(part, at) : null;
      if (!round) {
        this.held[i]?.sound.pause();
        return;
      }
      const { sound, level } = (this.held[i] ??= this.make());
      level.gain.setTargetAtTime(gain * part.voiceGain, level.context.currentTime, 0.03);
      const url = this.urlOf(take);
      if (!sound.src.endsWith(url)) sound.src = url;
      // Unknown until its header has arrived; the next look will know.
      const long = Number.isFinite(sound.duration) ? sound.duration : part.roundS;
      const there = long * throughAt(part, round.plays, round.at);
      const goes = (part.through[round.plays]?.length ?? 0) > 0;
      const from = Math.max(0, Math.min(round.at, round.arrangement.durationS - READ_S));
      const read = throughAt(part, round.plays, from + READ_S) - throughAt(part, round.plays, from);
      const pace = Math.min(FASTEST, Math.max(SLOWEST, goes ? (long * read) / READ_S : long / part.roundS));
      if (Math.abs(pace / sound.playbackRate - 1) > (goes ? SAME_PACE : 0)) sound.playbackRate = pace;
      if (Math.abs(sound.currentTime - there) > (goes ? PATH_SLIP_S : SLIP_S)) sound.currentTime = there;
      if (sound.paused) {
        // dev-lint: allow-ignored-error it plays at the next look, or the music goes on without it
        sound.play().catch(() => {});
      }
    });
  }

  /** Stop them, or all but the first `playing`. */
  rest(playing = 0): void {
    for (const { sound } of this.held.slice(playing)) sound.pause();
  }

  private make(): Original {
    const { context } = this.out;
    if (!(context instanceof AudioContext)) throw new Error("recordings are played live");
    const sound = new Audio();
    sound.preload = "auto";
    sound.preservesPitch = true;
    const level = new GainNode(context, { gain: 0 });
    context.createMediaElementSource(sound).connect(level).connect(this.out);
    return { sound, level };
  }
}
