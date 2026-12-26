import { describe, expect, it } from "vitest";

import type { Arrangement, Part } from "../models";
import { type Music, carriedOver, inStep, roundAt } from "./music";

const lasting = (durationS: number): Arrangement => ({
  durationS,
  waves: [],
  phases: [],
  chorus: null,
  strikes: [],
  bursts: [],
  dry: 1,
  wet: 0,
});

/** A part that takes `roundS`, starting at these moments, in a piece of `durationS`. */
const part = (roundS: number, durationS: number, starts: readonly number[]): Part => ({
  durationS,
  roundS,
  plays: {
    arrangements: [lasting(roundS)],
    rounds: starts.map((startS) => ({ startS, plays: 0 })),
  },
  scale: [],
  tonicHz: 100,
  melody: [],
  voiceGain: 1,
});

const music = (roundS: number, rounds: number): Music => [
  { part: part(roundS, roundS * rounds, [0]), take: "a", gain: 1 },
];

describe("roundAt", () => {
  const twice = part(4, 20, [2, 12]);

  it("says how far into which time it is", () => {
    expect(roundAt(twice, 3)?.at).toBe(1);
    expect(roundAt(twice, 15.5)?.at).toBe(3.5);
  });

  it("is nothing before a part joins in, and while it rests", () => {
    for (const at of [0, 1.9, 6, 11, 16.1]) expect(roundAt(twice, at)).toBeNull();
  });
});

describe("carriedOver", () => {
  it("stays where it is when the piece gets longer or another part", () => {
    expect(carriedOver(music(20, 1), music(20, 6), 13)).toBe(13);
  });

  it("is as far into the same round at another pace", () => {
    expect(carriedOver(music(20, 6), music(40, 6), 50)).toBe(100);
  });

  it("is in the first round where there are not as many any more", () => {
    expect(carriedOver(music(20, 6), music(20, 2), 65)).toBe(5);
  });

  it("begins where nothing was played before", () => {
    expect(carriedOver(null, music(20, 1), 0)).toBe(0);
  });
});

describe("inStep", () => {
  it("is so only when both the rounds and the whole are as long", () => {
    expect(inStep(music(20, 6), music(20, 6))).toBe(true);
    expect(inStep(music(20, 6), music(20, 5))).toBe(false);
    expect(inStep(music(20, 6), music(40, 3))).toBe(false);
    expect(inStep(null, music(20, 6))).toBe(false);
  });
});
