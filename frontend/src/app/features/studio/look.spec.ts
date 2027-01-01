import { describe, expect, it } from "vitest";

import type { Arrangement, Part } from "../../models";
import { PartLook, look, paletteOf, tint } from "./look";

/** Ten seconds with nothing in them. */
const EMPTY: Arrangement = {
  durationS: 10,
  waves: [[1]],
  phases: [0],
  chorus: null,
  strikes: [],
  bursts: [],
  dry: [1],
  wet: [0],
};

/** Once through a part that sounds like this. */
const looks = (arrangement: Partial<Arrangement>, melody: (number | null)[] = []) =>
  look({ ...EMPTY, ...arrangement }, { melody, roundS: 10 });

/** A voice at one pitch for ten seconds, this loud at each of 501 points. */
const chorus = (hz: number, gain: (i: number) => number): Arrangement["chorus"] => ({
  stepS: 0.02,
  colour: new Array<number>(501).fill(0.5),
  lines: [{ pan: 0, hz: new Array<number>(501).fill(hz), gain: Array.from({ length: 501 }, (_, i) => gain(i)) }],
  breath: null,
});

describe("look", () => {
  it("keeps everything that sounds in view, and the singer with it", () => {
    const { low, high } = looks(
      {
        chorus: chorus(220, () => 0.5),
        strikes: [{ startS: 1, ringS: 2, hz: 880, gain: 1, pan: 0, colour: [0.5, 0.2] }],
      },
      [110, null, 110],
    );
    expect(low).toBeLessThan(Math.log2(110));
    expect(high).toBeGreaterThan(Math.log2(880));
    // And no higher than it has to, or everything is a line at the bottom.
    expect(high - low).toBeLessThan(4);
  });

  it("does not let one stray frame flatten the rest", () => {
    const melody = Array.from({ length: 1000 }, (_, i) => (i === 500 ? 4000 : 200));
    const { high } = looks({}, melody);
    expect(high).toBeLessThan(Math.log2(600));
  });

  it("makes the loudest moment as thick as it gets, however quiet the piece", () => {
    const { ribbons } = looks({ chorus: chorus(220, (i) => 0.0001 * i) });
    expect(Math.max(...(ribbons[0]?.width ?? []))).toBeCloseTo(1);
  });

  it("has a gap in the melody where the singer had no pitch", () => {
    const { melody } = looks({}, [200, null, 400]);
    expect([...melody]).toEqual([Math.fround(Math.log2(200)), NaN, Math.fround(Math.log2(400))]);
  });
});

describe("PartLook", () => {
  /** Ten seconds that are loud in the second half, playing at these moments of a minute. */
  const part = (starts: readonly number[]): Part => ({
    durationS: 60,
    roundS: 10,
    plays: {
      arrangements: [{ ...EMPTY, chorus: chorus(220, (i) => (i > 250 ? 0.02 : 0)) }],
      rounds: starts.map((startS) => ({ startS, plays: 0 })),
    },
    scale: [0],
    tonicHz: 120,
    melody: [],
    stretch: { fromS: 0, toS: 10 },
    through: [[]],
    beatS: null,
    voiceGain: 1,
  });

  it("shows in a row where in the piece it is loud, against its own loudest", () => {
    const { bars } = new PartLook(part([0, 30]), 1);
    const height = (second: number): number | undefined =>
      bars[Math.floor((second / 60) * bars.length)]?.height;
    for (const loud of [7, 37]) expect(height(loud)).toBeCloseTo(1);
    // Soft, over, and not begun.
    for (const still of [2, 15, 29, 50]) expect(height(still)).toBe(0);
  });

  it("is looked at once, in colours of its own", () => {
    const looked = new PartLook(part([0]), 1);
    expect(looked.round(0)).toBe(looked.round(0));
    expect(looked.round(0)?.palette).not.toBe(paletteOf(0));
    expect(looked.round(1)).toBeNull();
  });
});

describe("tint", () => {
  it("stays a colour at the ends of the range and past them", () => {
    for (const colour of [-1, 0, 0.5, 1, 2]) {
      expect(tint(colour, 0.5)).toMatch(/^rgb\(\d+ \d+ \d+ \/ 0\.500\)$/);
    }
    expect(tint(-1, 1)).toBe(tint(0, 1));
    expect(tint(0.3, 1, 1)).toBe("rgb(255 255 255 / 1.000)");
  });
});
