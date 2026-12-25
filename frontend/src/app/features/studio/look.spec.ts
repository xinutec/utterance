import { describe, expect, it } from "vitest";

import type { Arrangement, Piece } from "../../models";
import { look, tint } from "./look";

/** Ten seconds with nothing in them. */
const EMPTY: Arrangement = {
  durationS: 10,
  waves: [[1]],
  phases: [0],
  chorus: null,
  strikes: [],
  bursts: [],
  dry: 1,
  wet: 0,
};

const piece = (arrangement: Partial<Arrangement>, melody: (number | null)[] = []): Piece => ({
  arrangement: { ...EMPTY, ...arrangement },
  scale: [0],
  tonicHz: 120,
  melody,
  voiceGain: 1,
});

/** A voice at one pitch for ten seconds, this loud at each of 501 points. */
const chorus = (hz: number, gain: (i: number) => number): Arrangement["chorus"] => ({
  stepS: 0.02,
  colour: new Array<number>(501).fill(0.5),
  lines: [{ pan: 0, hz: new Array<number>(501).fill(hz), gain: Array.from({ length: 501 }, (_, i) => gain(i)) }],
  breath: null,
});

describe("look", () => {
  it("keeps everything that sounds in view, and the singer with it", () => {
    const { low, high } = look(
      piece(
        {
          chorus: chorus(220, () => 0.5),
          strikes: [{ startS: 1, ringS: 2, hz: 880, gain: 1, pan: 0, colour: [0.5, 0.2] }],
        },
        [110, null, 110],
      ),
    );
    expect(low).toBeLessThan(Math.log2(110));
    expect(high).toBeGreaterThan(Math.log2(880));
    // And no higher than it has to, or everything is a line at the bottom.
    expect(high - low).toBeLessThan(4);
  });

  it("does not let one stray frame flatten the rest", () => {
    const melody = Array.from({ length: 1000 }, (_, i) => (i === 500 ? 4000 : 200));
    const { high } = look(piece({}, melody));
    expect(high).toBeLessThan(Math.log2(600));
  });

  it("makes the loudest moment as thick as it gets, however quiet the piece", () => {
    const { ribbons } = look(piece({ chorus: chorus(220, (i) => 0.0001 * i) }));
    expect(Math.max(...(ribbons[0]?.width ?? []))).toBeCloseTo(1);
  });

  it("shows where the piece is loud in a row, against its own loudest", () => {
    const { bars } = look(piece({ chorus: chorus(220, (i) => (i > 250 ? 0.02 : 0)) }));
    const heights = bars.map((bar) => bar.height);
    expect(heights[10]).toBe(0);
    expect(heights.at(-10)).toBeCloseTo(1);
  });

  it("has a gap in the melody where the singer had no pitch", () => {
    const { melody } = look(piece({}, [200, null, 400]));
    expect([...melody]).toEqual([Math.fround(Math.log2(200)), NaN, Math.fround(Math.log2(400))]);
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
