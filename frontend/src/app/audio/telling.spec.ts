import { describe, expect, it } from "vitest";

import { Splicer, type Stretch } from "./telling";

const RATE = 44_100;

/** Somebody humming, low, with a few overtones. */
const hum = (seconds: number, hz = 110): Float32Array =>
  Float32Array.from({ length: Math.round(seconds * RATE) }, (_, i) => {
    const turn = (2 * Math.PI * hz * i) / RATE;
    return 0.2 * (Math.sin(turn) + 0.6 * Math.sin(2 * turn + 1) + 0.4 * Math.sin(5 * turn + 2));
  });

/** All of a recording in stretches, as long as the music made of it takes. */
function told(samples: Float32Array, where: (at: number) => number, lasts: number): Stretch[] {
  const splicer = new Splicer(samples, RATE, where, 0, lasts);
  const stretches: Stretch[] = [];
  while (!splicer.over) stretches.push(splicer.cut());
  return stretches;
}

/** What is heard of them, each giving way to the next as the player has it. */
function heard(samples: Float32Array, stretches: readonly Stretch[], lasts: number): Float32Array {
  const out = new Float32Array(Math.round(lasts * RATE));
  const fade = Math.round(0.01 * RATE);
  for (const stretch of stretches) {
    const [at, from, count] = [stretch.at, stretch.from, stretch.lasts].map((s) => Math.round(s * RATE)) as [number, number, number];
    for (let i = 0; i < count + fade && at + i < out.length; i++) {
      const level = Math.min(1, at === 0 ? 1 : i / fade, (count + fade - i) / fade);
      out[at + i] = (out[at + i] ?? 0) + level * (samples[from + i] ?? 0);
    }
  }
  return out;
}

const rms = (samples: Float32Array): number => Math.sqrt(samples.reduce((sum, x) => sum + x * x, 0) / samples.length);

/** Seconds of every recording here. */
const LONG = 1.2;

/** Ways to go through one: evenly, slower and quicker, and never the same for long. */
const WAYS: readonly (readonly [string, number, (at: number) => number])[] = [
  ["a little quicker", LONG / 1.15, (at) => 1.15 * at],
  ["a little slower", LONG / 0.85, (at) => 0.85 * at],
  ["half as fast", 2 * LONG, (at) => at / 2],
  ["five times as slowly", 5 * LONG, (at) => at / 5],
  ["twice as fast", LONG / 2, (at) => 2 * at],
  ["now this and now that", LONG, (at) => at + 0.05 * Math.sin(6 * at)],
];

describe("a recording told along with the music", () => {
  it("is played as it is, at its own pace", () => {
    const stretches = told(hum(LONG), (at) => at, LONG);
    expect(stretches).toHaveLength(1);
    expect(stretches[0]).toMatchObject({ at: 0, from: 0 });
    expect(stretches[0]?.lasts).toBeCloseTo(LONG);
  });

  for (const [name, lasts, where] of WAYS) {
    it(`is where it should be at every moment, without a gap: ${name}`, () => {
      const stretches = told(hum(LONG), where, lasts);
      let at = 0;
      for (const stretch of stretches) {
        expect(stretch.at).toBeCloseTo(at, 6);
        at += stretch.lasts;
        for (const s of [0, stretch.lasts / 2, stretch.lasts]) {
          expect(Math.abs(stretch.from + s - where(stretch.at + s))).toBeLessThan(0.03);
        }
      }
      expect(at).toBeCloseTo(lasts, 6);
    });

    it(`stays one voice where it goes on from elsewhere: ${name}`, () => {
      const samples = hum(LONG);
      const out = heard(samples, told(samples, where, lasts), lasts);
      const whole = rms(samples);
      const turn = Math.round(RATE / 110);
      // But for where it begins and ends, as loud at every turn as it was.
      for (let i = turn; i + 12 * turn < out.length; i += turn) {
        expect(rms(out.subarray(i, i + 2 * turn)) / whole).toBeGreaterThan(0.85);
      }
    });
  }

  it("goes on from where it should be when it is taken up in the middle", () => {
    const splicer = new Splicer(hum(4), RATE, (at) => at / 2, 3, 8);
    expect(splicer.cut()).toMatchObject({ at: 3, from: 1.5 });
  });
});
