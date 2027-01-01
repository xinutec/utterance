import { readFileSync } from "node:fs";

import { type Page, type Route, test as base, expect } from "@playwright/test";

import type {
  Arrangement,
  Controls,
  ErrorBody,
  Kept,
  Noticed,
  Part,
  RecordingDetail,
  RecordingMeta,
  SpeakerCorners,
  Voiceprint,
  VoiceSummary,
} from "../src/app/models";

/**
 * A backend for the page checks, typed against the wire: a change to the API that
 * leaves these behind fails the typecheck, instead of the checks going on testing a
 * shape nobody sends any more.
 */

export const TAKE: RecordingMeta = {
  id: "0123456789abcdef",
  label: "brother, take 1",
  createdAtMs: 1_700_000_000_000,
  durationS: 28.4,
  sampleRateHz: 48_000,
  voicedFraction: 0.62,
  onsetCount: 74,
  peak: 0.71,
  clipped: false,
  role: "material",
  schemaVersion: 9,
  sketch: {
    level: Array.from({ length: 72 }, (_, i) => Math.round(50 + 45 * Math.sin(i / 5))),
    pitch: Array.from({ length: 72 }, (_, i) => (i % 9 < 6 ? Math.round(50 + 45 * Math.sin(i / 11)) : null)),
  },
  voice: { fromS: 0.42, toS: 27.33 },
};

/** Another take, where one is to play over the first. */
export const OTHER: RecordingMeta = { ...TAKE, id: "bbbbbbbbbbbbbbbb", label: "humming", durationS: 7, voice: { fromS: 1, toS: 6 } };

/** One of the vowels, which make the voice and are not listed with the takes. */
export const VOWEL: RecordingMeta = { ...TAKE, id: "aaaaaaaaaaaaaaaa", label: "steady-ah", role: "calibration" };

/** Where the take has its own screen. */
export const STUDIO = `/take/${TAKE.id}`;

/** A voiceprint with enough frames that the charts draw real curves. */
function voiceprint(): Voiceprint {
  const count = 400;
  const frames = Array.from({ length: count }, (_, i) => i);
  // Voiced in bursts, so that every curve has gaps in it.
  const voiced = (value: (i: number) => number): (number | null)[] =>
    frames.map((i) => (i % 50 < 30 ? value(i) : null));
  return {
    schemaVersion: 9,
    source: { sampleRateHz: 48_000, channels: 1, durationS: 28.4, peak: 0.71, clippedFraction: 0 },
    frame: { analysisRateHz: 16_000, hopS: 0.01, count },
    pitch: {
      hz: voiced((i) => 120 + 3 * Math.sin(i / 12)),
      aperiodicity: frames.map((i) => (i % 50 < 30 ? 0.08 : 0.9)),
      highBandAperiodicity: voiced(() => 0.3),
    },
    formants: {
      f1: voiced((i) => 500 + 200 * Math.sin(i / 30)),
      f2: voiced((i) => 1400 + 700 * Math.cos(i / 30)),
      f3: voiced(() => 2700),
    },
    rmsDb: frames.map((i) => (i % 50 < 30 ? -18 + 6 * Math.sin(i / 7) : -70)),
    events: {
      flux: frames.map((i) => (i % 50 === 0 ? 1 : Math.abs(Math.sin(i / 5)) * 0.2)),
      onsetFrames: frames.filter((i) => i % 50 === 0),
      onsetTimesS: frames.filter((i) => i % 50 === 0).map((i) => i * 0.01),
    },
    texture: {
      centroidHz: frames.map((i) => (i % 50 < 30 ? 700 : 5200)),
      flatness: frames.map((i) => (i % 50 < 30 ? 0.02 : 0.8)),
      tiltDbPerOctave: frames.map((i) => (i % 50 < 30 ? -12 : -3)),
    },
    partials: {
      framesUsed: 240,
      f0Hz: 119.3,
      partials: Array.from({ length: 12 }, (_, k) => ({
        number: k + 1,
        ratio: k + 1,
        amplitude: 1 / (k + 1),
        presence: 1,
      })),
    },
  };
}

const VOICE: VoiceSummary = {
  tonicHz: 119.7,
  scale: [
    { cents: 0, ratio: 1, depth: 0 },
    { cents: 386, ratio: 1.25, depth: 0.053 },
    { cents: 702, ratio: 1.5, depth: 0.138 },
    { cents: 1200, ratio: 2, depth: 0 },
  ],
  notes: [
    { cents: 0, ratio: 1, depth: 0 },
    { cents: 316, ratio: 1.2, depth: 0.097 },
    { cents: 386, ratio: 1.25, depth: 0.053 },
    { cents: 582, ratio: 1.4, depth: 0.041 },
    { cents: 702, ratio: 1.5, depth: 0.138 },
    { cents: 884, ratio: 1.666, depth: 0.155 },
  ],
  roughness: Array.from({ length: 121 }, (_, i) => 0.5 + 0.4 * Math.sin(i / 7)),
  calibrationId: VOWEL.id,
  calibrationLabel: VOWEL.label,
  takes: 6,
  refusals: [],
};

/**
 * Enough of the real table (`utterance-mapping/src/params.rs`) for every kind of
 * knob: counted, a share, one only bells have, one put away under *More*.
 */
const CONTROLS: Controls = {
  knobs: [
    { name: "bind", label: "Tuning", ends: ["Piano", "Voice"], min: 0, max: 1, step: 0.05, unit: "%", default: 1, about: "Where the notes sit: on the piano's twelve, or exactly where the sound of this voice puts them.", group: "harmony", mappings: ["field", "tonnetz", "notes"], scale: "even", carries: null, primary: true },
    { name: "voices", label: "Voices", ends: ["One", "Twelve"], min: 1, max: 12, step: 1, unit: "", default: 5, about: "How many tones sound at once.", group: "harmony", mappings: ["field", "tonnetz"], scale: "even", carries: { texture: [2.2, -1], bells: [0, 0] }, primary: true },
    { name: "voicing", label: "Lips", ends: ["Unheard", "Heard"], min: 0, max: 1, step: 0.05, unit: "%", default: 0.5, about: "How much rounded or spread lips show in the chord.", group: "harmony", mappings: ["field", "tonnetz"], scale: "even", carries: { texture: [0, 0], bells: [0, 0] }, primary: false },
    { name: "pace", label: "Pace", ends: ["Slow", "Fast"], min: 0.2, max: 2, step: 0.05, unit: "×", default: 1, about: "How fast it goes by, against the voice.", group: "movement", mappings: ["field", "tonnetz", "notes"], scale: "ratio", carries: { texture: [0, 8], bells: [6, 1] }, primary: true },
    { name: "smooth", label: "Smoothness", ends: ["Syllables", "Phrases"], min: 0, max: 2, step: 0.05, unit: "s", default: 0.15, about: "How much of the voice's quick movement is smoothed over.", group: "movement", mappings: ["field", "tonnetz"], scale: "root", carries: { texture: [0, -6.5], bells: [0, 0] }, primary: true },
    { name: "reach", label: "Follow the vowels", ends: ["Still", "Far"], min: 0, max: 3, step: 0.05, unit: "×", default: 1, about: "How far the music travels when the vowel changes.", group: "movement", mappings: ["field", "tonnetz", "notes"], scale: "even", carries: { texture: [0.5, 1], bells: [8.5, -2] }, primary: false },
    { name: "ring", label: "Ring", ends: ["Short", "Long"], min: 0.2, max: 8, step: 0.1, unit: "s", default: 2.5, about: "How long a struck note rings.", group: "movement", mappings: ["notes"], scale: "ratio", carries: { texture: [0, 0], bells: [1, -16] }, primary: true },
    { name: "tone", label: "Brightness", ends: ["Dark", "Bright"], min: -1, max: 1, step: 0.05, unit: "%", default: 0, about: "Darker or brighter, between the darkest and the brightest vowel of this voice.", group: "tone", mappings: ["field", "tonnetz", "notes"], scale: "even", carries: { texture: [5.5, -1], bells: [3.5, 0] }, primary: true },
    { name: "consonants", label: "Consonants", ends: ["None", "Loud"], min: 0, max: 2, step: 0.05, unit: "×", default: 1, about: "How loud the hiss of the consonants is.", group: "tone", mappings: ["field", "tonnetz", "notes"], scale: "even", carries: { texture: [0.5, 2.5], bells: [1, 1.5] }, primary: false },
  ],
  mappings: [
    { name: "field", label: "Flow", makes: "texture", about: "The tones slide with the voice and never stop." },
    { name: "tonnetz", label: "Chords", makes: "texture", about: "Chords built from the two clearest intervals of the voice. They hold while the mouth holds, and change a note or two at a time." },
    { name: "notes", label: "Bells", makes: "events", about: "A struck note, left to ring, each time the voice moves to another." },
  ],
  moods: [
    { name: "Choir", about: "Chords that breathe with the voice", settings: "mapping=tonnetz&voices=7" },
    { name: "Slow tide", about: "Half asleep, and nothing stops", settings: "mapping=field&pace=0.4&smooth=0.8" },
    { name: "Glass", about: "Bells, far apart, ringing on", settings: "mapping=notes&ring=5" },
    { name: "Music box", about: "Small bells over quiet chords", settings: "mapping=tonnetz,notes&voices=3&ring=1.5" },
  ],
  roles: [
    { name: "High bells", about: "Struck notes, an octave above", settings: "mapping=notes&ring=3.5" },
    { name: "High choir", about: "More voices, an octave above", settings: "mapping=tonnetz&voices=4" },
    { name: "Bass", about: "Two low voices, an octave below", settings: "mapping=field&voices=2" },
  ],
  map: {
    texture: { middle: [4.4, 3], half: [3.5, 6] },
    bells: { middle: [9.9, -11], half: [6, 8] },
  },
};

/** The same with the whole of the real table, as `cargo test --test map` writes it down. */
const real = JSON.parse(readFileSync("../tests/map.json", "utf8")) as Pick<Controls, "knobs" | "moods"> & {
  sheets: Controls["map"];
};
export const WHOLE_TABLE: Controls = { ...CONTROLS, knobs: real.knobs, moods: real.moods, map: real.sheets };

/** Seconds of music a take makes at its own pace: the one a page is about, and any other. */
const FIRST_S = 24;
const OTHER_S = 7;

/** Seconds once through a take takes as these settings have it, or through a stretch of it. */
function lasts(settings: URLSearchParams, wholeS: number): number {
  const [from = 0, to = wholeS] = (settings.get("trim")?.split("_") ?? []).map(Number);
  return (to - from) / Number(settings.get("pace") ?? 1);
}

/** The part some settings ask for: what sings and what rings, for how long and how often. */
export function part(settings: URLSearchParams): Part {
  const nested = settings.get("part");
  const own = nested === null ? settings : new URLSearchParams(nested);
  const firstS = lasts(settings, FIRST_S);
  const roundS = nested === null ? firstS : lasts(own, OTHER_S);
  const goes = own.has("path");
  const durationS = firstS * Number(settings.get("rounds") ?? 1);
  const everyS = own.get("returns") === "freely" ? roundS : firstS * Math.ceil(roundS / firstS);
  const joinsS = firstS * Number(own.get("at") ?? 0);
  const times = Math.ceil((durationS - joinsS) / everyS);
  return {
    durationS,
    roundS,
    plays: {
      // On a path every round is another, though here they sound the same.
      arrangements: Array.from({ length: goes ? times : 1 }, () => arrangement(own, roundS)),
      rounds: Array.from({ length: times }, (_, i) => ({ startS: joinsS + i * everyS, plays: goes ? i : 0 })),
    },
    // All of the hum there is for every recording.
    stretch: { fromS: 0, toS: 3 },
    through: Array.from({ length: goes ? times : 1 }, () =>
      goes ? Array.from({ length: Math.ceil(10 * roundS) + 1 }, (_, i) => Math.min(1, i / (10 * roundS))) : [],
    ),
    scale: [0, 316, 386, 582, 702, 884],
    tonicHz: 119.7,
    beatS: Number(settings.get("beat") ?? 0) > 0 ? 0.6 : null,
    melody: Array.from({ length: 600 }, (_, i) => (i % 50 < 35 ? Math.round(140 + 30 * Math.sin(i / 20)) : null)),
    voiceGain: 1,
  };
}

function arrangement(settings: URLSearchParams, durationS: number): Arrangement {
  const mapping = settings.get("mapping") ?? "";
  const stepS = 0.1;
  const points = Array.from({ length: Math.round(durationS / stepS) + 1 }, (_, i) => i / 10);
  const last = points.length - 1;
  // Breathing in and out, from silence into silence.
  const swell = points.map((t, i) => (i === 0 || i === last ? 0 : 0.1 * Math.max(0, Math.sin(t))));
  return {
    durationS,
    waves: [
      [1, 0.3, 0.05],
      [0.5, 0.4, 0.3, 0.2, 0.1],
    ],
    phases: [0, 0.25, 0.5, 0.75, 0],
    chorus: /field|tonnetz/.test(mapping)
      ? {
          stepS,
          colour: points.map((t) => 0.5 + 0.5 * Math.sin(t / 3)),
          lines: Array.from({ length: Number(settings.get("voices") ?? 5) }, (_, v) => ({
            pan: v % 2 === 0 ? -0.4 : 0.4,
            hz: points.map((t) => 119.7 * 1.25 ** v * (1 + 0.05 * Math.sin(t / 4))),
            gain: swell,
          })),
          breath: null,
        }
      : null,
    strikes: mapping.includes("notes")
      ? Array.from({ length: 12 }, (_, i) => ({
          startS: (i * durationS) / 12,
          ringS: 2.5,
          hz: 240 * 1.2 ** (i % 5),
          gain: 0.2,
          pan: 0,
          colour: [0.8, 0.2],
        }))
      : [],
    bursts: Array.from({ length: 8 }, (_, i) => ({
      startS: 1 + (i * durationS) / 9,
      durationS: 0.12,
      hz: 5000,
      q: 1.2,
      gain: 0.1,
      pan: 0,
    })),
    dry: [1],
    wet: [0.4],
  };
}

const CORNERS: SpeakerCorners = {
  corners: [
    { step: "vowel-ee", corner: "closeFront", f1Hz: 290, f2Hz: 2200, f1SpreadHz: 20, f2SpreadHz: 60, frames: 380 },
    { step: "vowel-ah", corner: "open", f1Hz: 700, f2Hz: 1150, f1SpreadHz: 25, f2SpreadHz: 50, frames: 400 },
    { step: "vowel-oo", corner: "closeBack", f1Hz: 320, f2Hz: 850, f1SpreadHz: 18, f2SpreadHz: 40, frames: 360 },
  ],
};

/** Three seconds of a low hum, as the backend writes a recording: one channel of sixteen bits. */
const HUM = Buffer.alloc(44 + 2 * 3 * 44_100);
HUM.writeUInt16LE(1, 22);
HUM.writeUInt16LE(16, 34);
for (let i = 0; i < 3 * 44_100; i++) HUM.writeInt16LE(Math.round(3000 * Math.sin((2 * Math.PI * 130 * i) / 44_100)), 44 + 2 * i);

/** A room that answers a click with the click: two channels of sixteen bits, as the backend writes them. */
const ROOM = Buffer.alloc(44 + 4 * 100);
ROOM.writeUInt16LE(2, 22);
ROOM.writeUInt16LE(16, 34);
ROOM.writeInt16LE(32_767, 44);
ROOM.writeInt16LE(32_767, 46);

/** Refuse a request the way the backend does. */
export const refuse = (route: Route, status: number, body: ErrorBody): Promise<void> =>
  route.fulfill({ status, json: body });

/** Answer a page's requests; `missed` hears of the ones nobody thought of. */
async function backend(page: Page, missed: (path: string) => void): Promise<void> {
  const take = (path: string): RegExp => new RegExp(`/api/recordings/[0-9a-f]+${path}(\\?|$)`);
  // The last one that matches answers, so the catch-all comes first.
  await page.route("**/api/**", (r) => {
    if (r.request().method() !== "GET") return r.fulfill({ status: 204, body: "" });
    missed(new URL(r.request().url()).pathname);
    return r.fulfill({ status: 404, body: "" });
  });
  await page.route("**/api/recordings", (r) => r.fulfill({ json: [TAKE, VOWEL] satisfies RecordingMeta[] }));
  await page.route(take(""), (r) => {
    if (r.request().method() !== "GET") return r.fallback();
    const meta = r.request().url().includes(VOWEL.id) ? VOWEL : TAKE;
    return r.fulfill({ json: { meta, voiceprint: voiceprint() } satisfies RecordingDetail });
  });
  await page.route(take("/part"), (r) =>
    r.fulfill({ json: part(new URL(r.request().url()).searchParams) }),
  );
  await page.route(take("/difference"), (r) =>
    r.fulfill({ json: { verdict: "clear", words: ["brighter", "fuller"] } satisfies Noticed }),
  );
  await page.route(take("/kept"), (r) => r.fulfill({ json: [] satisfies Kept[] }));
  await page.route(take("/sound"), (r) => r.fulfill({ contentType: "audio/wav", body: HUM }));
  await page.route("**/api/room", (r) => r.fulfill({ contentType: "audio/wav", body: ROOM }));
  await page.route("**/api/speaker/corners", (r) => r.fulfill({ json: CORNERS }));
  await page.route("**/api/voice", (r) => r.fulfill({ json: VOICE }));
  await page.route("**/api/controls", (r) => r.fulfill({ json: CONTROLS }));
}

/**
 * A test whose page has a backend. A request it does not know fails the test: a
 * catch-all that answered quietly is how a chart once went undrawn for months.
 *
 * Its loudspeaker and its microphone are pretended, both in real time: a runner has
 * neither, and nobody wants to hear this one.
 */
export const test = base.extend({
  launchOptions: [
    {
      args: [
        "--disable-audio-output",
        "--use-fake-device-for-media-stream",
        "--use-fake-ui-for-media-stream",
      ],
    },
    { scope: "worker" },
  ],
  page: async ({ page }, use) => {
    const missed: string[] = [];
    const broken: string[] = [];
    page.on("pageerror", (error) => broken.push(error.message));
    page.on("console", (message) => {
      // A request refused is said there as well, and some tests refuse them.
      const refused = message.text().startsWith("Failed to load resource");
      if (message.type() === "error" && !refused) broken.push(message.text());
    });
    await backend(page, (path) => missed.push(path));
    await use(page);
    expect(missed, "the page asked for something the mocks do not answer").toEqual([]);
    expect(broken, "something in the page went wrong, seen or not").toEqual([]);
  },
});

export { expect };
