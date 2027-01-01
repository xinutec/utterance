import { describe, expect, it } from "vitest";

import type { Arrangement, Loop } from "../../models";
import { beatsAbout } from "./stage-picture";

/** Two rounds of two bars each, half a second to a beat. */
const plays: Loop = {
  arrangements: [{ durationS: 4 } as Arrangement],
  rounds: [
    { startS: 0, plays: 0 },
    { startS: 4, plays: 0 },
  ],
};
const once = (startS: number): number[] => [startS];
const about = { before: 1.1, after: 2.1 };

describe("beatsAbout", () => {
  it("has every beat in view once, across the seam of two rounds, and knows where a bar begins", () => {
    const beats = beatsAbout({ beatS: 0.5, plays }, once, 3.5, about);
    expect(beats.map(({ away }) => away)).toEqual([-1, -0.5, 0, 0.5, 1, 1.5, 2]);
    expect(beats.filter(({ bar }) => bar).map(({ away }) => away)).toEqual([0.5]);
  });

  it("has none before the piece begins and after it ends, unless it comes round", () => {
    const at = (times: (startS: number) => number[], now: number): number[] =>
      beatsAbout({ beatS: 0.5, plays }, times, now, about).map(({ away }) => away + now);
    expect(Math.min(...at(once, 0.5))).toBe(0);
    expect(Math.max(...at(once, 7.5))).toBe(7.5);
    expect(Math.max(...at((startS) => [startS, startS + 8], 7.5))).toBe(9.5);
  });

  it("has none where no beat is kept", () => {
    expect(beatsAbout({ beatS: null, plays }, once, 3.5, about)).toEqual([]);
  });
});
