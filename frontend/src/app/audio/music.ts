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

/** Seconds between two looks at where in its take a part is. The backend has the same. */
const LOOK_S = 0.1;

/** How far through what it plays of its take a part is, 0..1, `at` seconds into one of its arrangements. */
export function throughAt(part: Part, plays: number, at: number): number {
  const looks = part.through[plays] ?? [];
  if (looks.length === 0) return Math.min(1, Math.max(0, at / part.roundS));
  const place = Math.max(0, at) / LOOK_S;
  const [from, to] = [looks[Math.floor(place)] ?? 1, looks[Math.floor(place) + 1] ?? 1];
  return from + (to - from) * (place % 1);
}

/** Which second of its recording is told with a part, `at` seconds into one of its arrangements. */
export function toldAt(part: Part, plays: number, at: number): number {
  const { fromS, toS } = part.stretch;
  return fromS + (toS - fromS) * throughAt(part, plays, at);
}

/** The moment of an arrangement at which that much of it has gone by. */
function momentOf(part: Part, plays: number, share: number): number {
  const looks = part.through[plays] ?? [];
  if (looks.length === 0) return share * part.roundS;
  const after = looks.findIndex((look) => look > share);
  const [from, to] = [looks[after - 1], looks[after]];
  if (from === undefined || to === undefined) return after === 0 ? 0 : (part.plays.arrangements[plays]?.durationS ?? 0);
  return (after - 1 + (share - from) / (to - from)) * LOOK_S;
}

/** How many rounds of the first part have gone by at a moment, parts of one included. */
export function roundsAt([{ part }]: Music, at: number): number {
  const { rounds } = part.plays;
  const begun = Math.max(0, rounds.filter((round) => round.startS <= at).length - 1);
  const round = rounds[begun];
  return round ? begun + throughAt(part, round.plays, at - round.startS) : 0;
}

/** The moment at which so many rounds have gone by. */
function secondsOf([{ part }]: Music, gone: number): number {
  const round = part.plays.rounds[Math.floor(gone)];
  return round ? round.startS + momentOf(part, round.plays, gone % 1) : part.durationS;
}

/**
 * Where to go on in `music`, `at` seconds into what was played before it: as far into the
 * same round of the first part, since at another pace that is another moment.
 */
export function carriedOver(before: Music | null, music: Music, at: number): number {
  const gone = roundsAt(before ?? music, Math.max(0, at));
  return secondsOf(music, gone < music[0].part.plays.rounds.length ? gone : gone % 1);
}

/** Whether two pieces come round at the same moments, so that one can turn into the other on the same clock. */
export function inStep(before: Music | null, music: Music): boolean {
  if (!before) return false;
  const [one, other] = [before[0].part, music[0].part];
  if (one === other) return true;
  const even = [one, other].every(({ through }) => through.every((looks) => looks.length === 0));
  return even && one.roundS === other.roundS && one.durationS === other.durationS;
}

/** Which time through a part it is at a moment of the piece, and how far into it: nothing while the part rests. */
export function roundAt(
  { plays }: Part,
  at: number,
): { readonly arrangement: Arrangement; readonly plays: number; readonly at: number } | null {
  const round = plays.rounds.filter((r) => r.startS <= at).at(-1);
  const arrangement = round && plays.arrangements[round.plays];
  if (!round || !arrangement || at >= round.startS + arrangement.durationS) return null;
  return { arrangement, plays: round.plays, at: at - round.startS };
}
