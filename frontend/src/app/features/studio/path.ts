/**
 * A way over the map: where the sound is as the piece goes by, as a finger drew it. The
 * backend plays it (`utterance-mapping/src/path.rs`); here it is drawn, shown and written.
 */

import { type Place, apart } from "./sound-map";

/** Somewhere it goes through, and when: how far into the piece, 0..1, by rounds of the first part. */
export interface Stop {
  readonly when: number;
  readonly place: Place;
}

/** Ascending, with straight lines between; it waits at both ends. Never empty. */
export type Path = readonly Stop[];

/** Parts of a whole that numbers are written in. The backend has the same. */
const PARTS = 1000;

/** Stops the backend takes. */
const MOST = 200;

/** Nearer than this to where the finger was is near enough, as a share of the way across. */
const NEAR = 0.012;

/** The place it is at, `when` of the way through. */
export function placeAt(path: Path, when: number): Place {
  const after = path.findIndex((stop) => stop.when > when);
  const to = path[after < 0 ? path.length - 1 : after];
  const from = after < 0 ? to : (path[after - 1] ?? to);
  return from && to ? between(from, to, when) : [0.5, 0.5];
}

function between(from: Stop, to: Stop, when: number): Place {
  const share = to.when > from.when ? Math.min(1, Math.max(0, (when - from.when) / (to.when - from.when))) : 0;
  const along = (axis: 0 | 1): number => from.place[axis] + (to.place[axis] - from.place[axis]) * share;
  return [along(0), along(1)];
}

/** The same way in as few stops as will do. */
export function simplified(stops: Path): Path {
  for (let near = NEAR; ; near *= 1.5) {
    const kept = thinned(stops, near);
    if (kept.length <= MOST) return kept;
  }
}

/** Without what lies near enough to the straight line past it. */
function thinned(stops: Path, near: number): Path {
  const [first, last] = [stops[0], stops.at(-1)];
  if (!first || !last || stops.length < 3) return stops;
  let [most, farthest] = [0, 0];
  stops.forEach((stop, i) => {
    const off = apart(stop.place, between(first, last, stop.when));
    if (i > 0 && i < stops.length - 1 && off > most) [most, farthest] = [off, i];
  });
  if (most <= near) return [first, last];
  return [...thinned(stops.slice(0, farthest + 1), near).slice(0, -1), ...thinned(stops.slice(farthest), near)];
}

/** `0.500.400_1000.610.430`: when, how bright and how lively, in thousandths. */
export function writePath(path: Path): string {
  const written = (n: number): number => Math.round(Math.min(1, Math.max(0, n)) * PARTS);
  return path.map(({ when, place }) => [when, ...place].map(written).join(".")).join("_");
}

/** The path somebody wrote, or none where that is none: a link is input from outside. */
export function readPath(written: string | null): Path | null {
  if (!written) return null;
  const stops = written.split("_").map((stop) => {
    const numbers = /^(\d{1,4})\.(\d{1,4})\.(\d{1,4})$/.exec(stop)?.slice(1).map((n) => Number(n) / PARTS) ?? [];
    const [when, right, up] = numbers;
    return when === undefined || right === undefined || up === undefined || Math.max(...numbers) > 1
      ? null
      : { when, place: [right, up] as const };
  });
  const path = stops.filter((stop) => stop !== null);
  const sound = path.length === stops.length && path.length <= MOST;
  return sound && path.every((stop, i) => i === 0 || stop.when >= (path[i - 1]?.when ?? 0)) ? path : null;
}
