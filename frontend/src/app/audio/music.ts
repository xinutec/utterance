/** What is played: every part of a piece, and where each of them is at a moment. */

import type { Arrangement, Part } from "../models";

/** One part as it is heard among the others. */
export interface Playing {
  readonly part: Part;
  /** The recording it is made from. */
  readonly take: string;
  /** Nothing at 0, which is a muted one. */
  readonly gain: number;
}

/** A piece: the first part, which it is measured by, and those that play over it. */
export type Music = readonly [Playing, ...Playing[]];

/** Seconds until the piece begins again. */
export function durationOf([first]: Music): number {
  return first.part.durationS;
}

/**
 * Where to go on in `music`, `at` seconds into what was played before it: as far into the
 * same round of the first part, since at another pace that is another moment.
 */
export function carriedOver(before: Music | null, music: Music, at: number): number {
  const { roundS } = music[0].part;
  const there = Math.max(0, at) * (before ? roundS / before[0].part.roundS : 1);
  return there < durationOf(music) ? there : there % roundS;
}

/** Whether two pieces come round at the same moments, so that one can turn into the other on the same clock. */
export function inStep(before: Music | null, music: Music): boolean {
  return before?.[0].part.roundS === music[0].part.roundS && durationOf(before) === durationOf(music);
}

/** Which time through a part it is at a moment of the piece, and how far into it: nothing while the part rests. */
export function roundAt(
  { plays }: Part,
  at: number,
): { readonly arrangement: Arrangement; readonly at: number } | null {
  const round = plays.rounds.filter((r) => r.startS <= at).at(-1);
  const arrangement = round && plays.arrangements[round.plays];
  if (!round || !arrangement || at >= round.startS + arrangement.durationS) return null;
  return { arrangement, at: at - round.startS };
}
