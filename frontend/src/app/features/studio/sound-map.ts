/**
 * The map of how the settings sound, as a finger moves over it.
 *
 * It is `utterance-mapping/src/map.rs`, which says what the map is and why; asking the
 * server at every move would be asking sixty times a second. `sound-map.spec.ts` holds
 * the two together.
 */

import type { Knob, MappingChoice, Sheet, Sheets } from "../../models";
import { type Manner, knobValue, withKnob } from "./settings";

/** A place on the map, 0..1: right toward bright, and up toward lively. */
export type Place = readonly [number, number];

/** How much sooner a near landmark counts than a far one. */
const NEARNESS = 3;

/** Rounds of sharing out what is left once a knob has come to its end. */
const ROUNDS = 5;

/** What the backend has to say about it. */
export interface Table {
  readonly knobs: readonly Knob[];
  readonly mappings: readonly MappingChoice[];
  readonly map: Sheets;
}

/** How far up its range each knob of the map is, 0..1. */
type Standing = readonly number[];

/** What a mood is to the map, and what somebody made themselves. */
interface Landmark {
  readonly bells: boolean;
  readonly standing: Standing;
  readonly place: Place;
}

export class SoundMap {
  /** The knobs that it moves. */
  private readonly knobs: readonly Knob[];
  private readonly moods: readonly Landmark[];

  constructor(
    private readonly table: Table,
    moods: readonly Manner[],
  ) {
    this.knobs = table.knobs.filter((knob) => knob.carries !== null);
    this.moods = moods.map((mood) => this.landmark(mood));
  }

  /** Where a way of playing lies, which may be off the map. */
  place(manner: Manner): Place {
    return this.landmark(manner).place;
  }

  /**
   * `manner` with its knobs as they are at a place: the moods round about, and settings of
   * somebody's `own` if there are any, blended and carried there.
   */
  sound<P extends Manner>(at: Place, manner: P, own: Manner | null): P {
    const bells = this.isBells(manner);
    const landmarks = own ? [...this.moods, this.landmark(own)] : this.moods;
    const near = landmarks
      .filter((landmark) => landmark.bells === bells)
      .map(({ standing, place }) => ({ standing, weight: Math.max(1e-4, apart(place, at)) ** -NEARNESS }));
    const all = near.reduce((sum, { weight }) => sum + weight, 0);
    const blend = this.knobs.map(
      (_, i) => near.reduce((sum, { standing, weight }) => sum + weight * (standing[i] ?? 0), 0) / all,
    );
    const there = this.carry(blend, at, bells);
    return this.knobs.reduce(
      (part, knob, i) =>
        knob.mappings.some((m) => manner.mapping.includes(m))
          ? withKnob(part, knob, valueAt(knob, there[i] ?? 0))
          : part,
      manner,
    );
  }

  private landmark(manner: Manner): Landmark {
    const bells = this.isBells(manner);
    const standing = this.knobs.map((knob) => standingOf(knob, knobValue(manner, knob)));
    return { bells, standing, place: this.placeOf(standing, bells) };
  }

  /** Whether it is bells and nothing else, which have a map of their own. */
  isBells({ mapping }: Manner): boolean {
    const events = this.table.mappings.filter((m) => m.makes === "events").map((m) => m.name);
    return mapping.every((m) => events.includes(m));
  }

  private sheet(bells: boolean): Sheet {
    return bells ? this.table.map.bells : this.table.map.texture;
  }

  private carries(knob: Knob | undefined, bells: boolean): Place {
    return (bells ? knob?.carries?.bells : knob?.carries?.texture) ?? [0, 0];
  }

  private placeOf(standing: Standing, bells: boolean): Place {
    const { middle, half } = this.sheet(bells);
    const along = (axis: 0 | 1): number => {
      const sum = standing.reduce((all, up, i) => all + up * this.carries(this.knobs[i], bells)[axis], 0);
      return 0.5 + (sum - middle[axis]) / (2 * half[axis]);
    };
    return [along(0), along(1)];
  }

  /**
   * Move knobs until the sound is at `to`, each by as much as it carries the sound that
   * way: the least there is to turn. One at its end leaves the rest to the others.
   */
  private carry(from: Standing, to: Place, bells: boolean): Standing {
    const standing = [...from];
    const here = this.placeOf(standing, bells);
    const { half } = this.sheet(bells);
    let [x, y] = [(to[0] - here[0]) * 2 * half[0], (to[1] - here[1]) * 2 * half[1]];
    let free = this.knobs
      .map((knob, i) => ({ i, carries: this.carries(knob, bells) }))
      .filter(({ carries }) => carries[0] !== 0 || carries[1] !== 0);
    for (let round = 0; round < ROUNDS; round++) {
      const sum = (of: (carries: Place) => number): number =>
        free.reduce((all, { carries }) => all + of(carries), 0);
      const [xx, yy, xy] = [sum((c) => c[0] * c[0]), sum((c) => c[1] * c[1]), sum((c) => c[0] * c[1])];
      const det = xx * yy - xy * xy;
      if (det < 1e-6) break;
      const by = [(yy * x - xy * y) / det, (xx * y - xy * x) / det] as const;
      free = free.filter(({ i, carries }) => {
        const was = standing[i] ?? 0;
        const wanted = was + carries[0] * by[0] + carries[1] * by[1];
        const got = Math.min(1, Math.max(0, wanted));
        x -= carries[0] * (got - was);
        y -= carries[1] * (got - was);
        standing[i] = got;
        return got === wanted;
      });
    }
    return standing;
  }
}

export const apart = (a: Place, b: Place): number => Math.hypot(a[0] - b[0], a[1] - b[1]);

/** A place on the map, or the nearest there is to one beyond its edges. */
export const within = ([right, up]: Place): Place => [
  Math.min(1, Math.max(0, right)),
  Math.min(1, Math.max(0, up)),
];

/** How far up its range a value of a knob is, as it is heard. */
function standingOf({ min, max, scale }: Knob, value: number): number {
  switch (scale) {
    case "even":
      return (value - min) / (max - min);
    case "ratio":
      return Math.log(value / min) / Math.log(max / min);
    case "root":
      return Math.sqrt((value - min) / (max - min));
  }
}

/** The value of a knob so far up its range, on the grid of its slider. */
function valueAt({ min, max, step, scale }: Knob, up: number): number {
  const along = { even: up, ratio: 0, root: up * up }[scale];
  const value = scale === "ratio" ? min * (max / min) ** up : min + (max - min) * along;
  // 0.15000000000000002 is a longer link and no other sound.
  return Number(Math.min(max, min + Math.round((value - min) / step) * step).toFixed(4));
}
