import { describe, expect, it } from "vitest";

import type { Arrangement, Part } from "../models";
import { type Music, carriedOver, inStep, roundAt, roundsAt, throughAt, toldAt } from "./music";

const lasting = (durationS: number): Arrangement => ({
  durationS,
  waves: [],
  phases: [],
  chorus: null,
  strikes: [],
  bursts: [],
  dry: [1],
  wet: [0],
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
  stretch: { fromS: 0, toS: roundS },
  through: [[]],
  beatS: null,
  voiceGain: 1,
});

const music = (roundS: number, rounds: number): Music => [
  { part: part(roundS, roundS * rounds, Array.from({ length: rounds }, (_, i) => i * roundS)), take: "a", gain: 1 },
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

/** Two rounds on a path: four seconds, slow and then quick, and two that go by evenly. */
const going: Music = [
  {
    part: {
      ...part(3, 6, []),
      plays: { arrangements: [lasting(4), lasting(2)], rounds: [{ startS: 0, plays: 0 }, { startS: 4, plays: 1 }] },
      through: [
        Array.from({ length: 41 }, (_, i) => (i <= 30 ? i / 120 : 0.25 + (0.75 * (i - 30)) / 10)),
        Array.from({ length: 21 }, (_, i) => i / 20),
      ],
    },
    take: "a",
    gain: 1,
  },
];

describe("a part on a path", () => {
  it("is as far through its take as the backend says", () => {
    expect(throughAt(going[0].part, 0, 3)).toBeCloseTo(0.25);
    expect(throughAt(going[0].part, 0, 3.5)).toBeCloseTo(0.625);
    expect(throughAt(going[0].part, 1, 1)).toBeCloseTo(0.5);
    expect(throughAt(going[0].part, 1, 9)).toBe(1);
  });

  it("tells its recording from there, and only the stretch of it that it plays", () => {
    const [{ part }] = going;
    expect(toldAt({ ...part, stretch: { fromS: 20, toS: 28 } }, 0, 3.5)).toBeCloseTo(25);
    expect(toldAt({ ...part, stretch: { fromS: 20, toS: 28 } }, 1, 9)).toBe(28);
  });

  it("counts its rounds by that", () => {
    for (const [at, rounds] of [[0, 0], [3, 0.25], [3.5, 0.625], [4, 1], [5, 1.5], [6, 2]] as const)
      expect(roundsAt(going, at)).toBeCloseTo(rounds);
  });

  it("is carried over to the same place in the music, there and back", () => {
    expect(carriedOver(going, music(10, 2), 3.5)).toBeCloseTo(6.25);
    expect(carriedOver(music(10, 2), going, 6.25)).toBeCloseTo(3.5);
    expect(carriedOver(music(10, 2), going, 15)).toBeCloseTo(5);
  });

  it("is in step with itself only", () => {
    expect(inStep(going, going)).toBe(true);
    expect(inStep(going, music(3, 2))).toBe(false);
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
