import { readFileSync } from "node:fs";

import { expect, test, type Page } from "@playwright/test";
import { ModuleKind, ScriptTarget, transpileModule } from "typescript";

import type * as Performer from "../src/app/audio/performance";

/**
 * The browser's performance against Rust's, which is what a piece sounds like when
 * it is downloaded: the page must play what the file will hold.
 */

/** How loud one stretch was, and how loud its changes from sample to sample, in dB: left, then right. */
type Stretch = readonly [number, number, number, number];

interface Scene {
  readonly name: string;
  readonly windowS: number;
  readonly withinDb: number;
  readonly durationS: number;
  readonly parts: readonly Performer.Voice[];
  readonly heard: readonly Stretch[];
}

/** Written by the Rust performer's own test, `utterance-realisation/tests/performed.rs`. */
const { scenes } = JSON.parse(
  readFileSync("../utterance-realisation/tests/performed.json", "utf8"),
) as { scenes: readonly Scene[] };

/** The performer as a page can load it: the built app hands it to nobody. */
const PERFORMER = transpileModule(readFileSync("src/app/audio/performance.ts", "utf8"), {
  compilerOptions: { module: ModuleKind.ESNext, target: ScriptTarget.ES2022 },
}).outputText;

/** Play a piece from `fromS` on in a room that answers with one click, `echoS` later. */
function heard(
  page: Page,
  { parts, durationS, windowS }: Pick<Scene, "parts" | "durationS" | "windowS">,
  { fromS = 0, echoS = 0 } = {},
): Promise<Stretch[]> {
  return page.evaluate(
    async ({ code, parts, durationS, windowS, fromS, echoS }) => {
      // The same noise every time, so that a run that passed passes again.
      let state = 1;
      Math.random = () => {
        state = (state * 48_271) % 2_147_483_647;
        return state / 2_147_483_647;
      };
      const url = URL.createObjectURL(new Blob([code], { type: "text/javascript" }));
      const { Ensemble, SAMPLE_RATE, openHall } = (await import(url)) as typeof Performer;

      const length = Math.round((durationS - fromS) * SAMPLE_RATE);
      const ctx = new OfflineAudioContext(2, length, SAMPLE_RATE);
      // At a level of its own in each ear, neither of them one: that is for the hall to see to.
      const echoes = [0.2, 0.6].map((level) => {
        const ear = new Float32Array(SAMPLE_RATE);
        ear[Math.round(echoS * SAMPLE_RATE)] = level;
        return ear;
      });
      const hall = openHall(ctx, echoes, ctx.destination);
      new Ensemble(hall, parts, 0, fromS, 0).schedule(Infinity);
      const sound = await ctx.startRendering();

      const level = (x: Float32Array): number =>
        Math.max(-70, 10 * Math.log10(x.reduce((sum, s) => sum + s * s, 0) / x.length));
      const window = Math.round(windowS * SAMPLE_RATE);
      return Array.from({ length: Math.floor(length / window) }, (_, i): [number, number, number, number] => {
        const [a, b, c, d] = [0, 1].flatMap((ear) => {
          const x = sound.getChannelData(ear).slice(i * window, (i + 1) * window);
          return [level(x), level(x.slice(1).map((s, k) => s - (x[k] ?? 0)))];
        });
        return [a ?? NaN, b ?? NaN, c ?? NaN, d ?? NaN];
      });
    },
    { code: PERFORMER, parts, durationS, windowS, fromS, echoS },
  );
}

/** The furthest apart two performances are, and where, or nothing if they are within `db`. */
function apart(a: readonly Stretch[], b: readonly Stretch[], db: number): string[] {
  expect(a.length).toBe(b.length);
  return a.flatMap((was, i) =>
    was.flatMap((level, k) => {
      const other = b[i]?.[k] ?? NaN;
      return Math.abs(level - other) <= db
        ? []
        : [`stretch ${i}, ${["left", "left's steps", "right", "right's steps"][k]}: ${level.toFixed(1)} and ${other.toFixed(1)} dB`];
    }),
  );
}

for (const scene of scenes) {
  test(`${scene.name}: the browser plays what Rust plays`, async ({ page }) => {
    expect(apart(scene.heard, await heard(page, scene), scene.withinDb)).toEqual([]);
  });
}

test("a piece taken up halfway goes on as it would have", async ({ page }) => {
  for (const scene of scenes.filter((s) => ["voices", "voices levelled on the way", "bells", "parts"].includes(s.name))) {
    const whole = await heard(page, scene);
    const rest = await heard(page, scene, { fromS: 1.1 });
    const gone = Math.round(1.1 / scene.windowS);
    // But for the first stretch, in which it arrives.
    expect(apart(whole.slice(gone + 1), rest.slice(1), scene.withinDb), scene.name).toEqual([]);
  }
});

test("the room answers each ear with its own echo, as loudly as it is asked to", async ({ page }) => {
  const [voices] = scenes;
  if (!voices) throw new Error("no scenes");
  const { windowS } = voices;
  const dry = await heard(page, voices);
  const parts = voices.parts.map(({ plays, gain }) => ({
    plays: { ...plays, arrangements: plays.arrangements.map((a) => ({ ...a, dry: [0], wet: [0.5] })) },
    gain,
  }));
  const wet = await heard(page, { ...voices, parts }, { echoS: windowS });
  const half = 20 * Math.log10(0.5);
  const quieter = dry.map((stretch): Stretch => {
    const [a, b, c, d] = stretch.map((db) => Math.max(-70, db + half));
    return [a ?? NaN, b ?? NaN, c ?? NaN, d ?? NaN];
  });
  expect(apart(quieter.slice(0, -1), wet.slice(1), voices.withinDb)).toEqual([]);
});
