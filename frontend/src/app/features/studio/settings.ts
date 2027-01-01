/**
 * What a listener has chosen, and the query string that carries it: one settings
 * string is a link, a mood, a kept version and a request, all the same.
 */

import type { Knob, KnobName, Mapping, MappingChoice, RecordingMeta, Returns, Stretch } from "../../models";
import { type Path, readPath, writePath } from "./path";

/** What a mood sets, and a hand at the sliders: which mappings, and where every knob is. */
export interface Manner {
  /** Mappings to hear; never empty. */
  readonly mapping: readonly Mapping[];
  /**
   * Knob values by name, only those moved from their default, so a link says
   * exactly what changed.
   */
  readonly knobs: Readonly<Partial<Record<KnobName, number>>>;
}

/** How one take is played among others. */
export interface PartSettings extends Manner {
  /** What it plays of its take, where that is not all of it. */
  readonly trim: Stretch | null;
  /** The way it goes over the map, if its sound does not stay where it is. */
  readonly path: Path | null;
  /** How loud against the other parts, 0..1. */
  readonly level: number;
  readonly muted: boolean;
}

/** A take that is played over the first one, and takes its notes from it. */
export interface Joined extends PartSettings {
  readonly take: string;
  /** Rounds of the first part until it joins in. */
  readonly at: number;
  readonly returns: Returns;
}

/** Every choice a piece depends on, beyond which take it is made from: that one is the first part. */
export interface Settings extends PartSettings {
  /** Take the scale comes from, or `null` to let the backend choose. */
  readonly calibration: string | null;
  /** How many rounds of the first part the piece lasts. */
  readonly rounds: number;
  readonly over: readonly Joined[];
}

/** Where a listener starts, before the backend has said anything. */
export const INITIAL_SETTINGS: Settings = {
  mapping: ["field"],
  knobs: {},
  trim: null,
  path: null,
  level: 1,
  muted: false,
  calibration: null,
  rounds: 1,
  over: [],
};

/** Rounds a piece may last, and seconds. The backend has the same limits. */
const MOST_ROUNDS = 100;
const LONGEST_S = 1800;

/** How many rounds a piece can last whose first part takes `roundS`. */
export function mostRounds(roundS: number): number {
  return Math.max(1, Math.min(MOST_ROUNDS, Math.floor(LONGEST_S / roundS)));
}

/** Parts there may be in all, the first included. The backend has the same limit. */
export const MOST_PARTS = 8;

/**
 * The query string of these settings, without the leading `?`, in a fixed order so
 * that the same choices are always the same string.
 */
export function settingsQuery(settings: Settings, knobs: readonly Knob[]): string {
  const query = new URLSearchParams();
  query.set("mapping", settings.mapping.join(","));
  if (settings.calibration) query.set("calibration", settings.calibration);
  write(query, settings, knobs);
  if (settings.rounds > 1) query.set("rounds", String(settings.rounds));
  for (const joined of settings.over) {
    // A whole query of its own within this one.
    const part = new URLSearchParams({ take: joined.take });
    if (joined.at > 0) part.set("at", String(joined.at));
    if (joined.returns !== "together") part.set("returns", joined.returns);
    part.set("mapping", joined.mapping.join(","));
    write(part, joined, knobs);
    query.append("part", part.toString());
  }
  return query.toString();
}

function write(query: URLSearchParams, part: PartSettings, knobs: readonly Knob[]): void {
  for (const knob of knobs) {
    const value = part.knobs[knob.name];
    if (value !== undefined) query.set(knob.name, String(value));
  }
  if (part.trim) query.set("trim", `${part.trim.fromS}_${part.trim.toS}`);
  if (part.path) query.set("path", writePath(part.path));
  if (part.level < 1) query.set("level", String(part.level));
  if (part.muted) query.set("muted", "true");
}

/**
 * The settings a query string describes — the inverse of {@link settingsQuery}.
 *
 * **A URL is input from outside**: an unpublished knob or a non-number is
 * dropped, an out-of-range value clamped. A knob at its default is dropped too,
 * so reading a link and writing it back gives the same link.
 */
export function parseSettings(
  query: string,
  knobs: readonly Knob[],
  offered: readonly MappingChoice[],
): Settings {
  const params = new URLSearchParams(query);
  const calibration = params.get("calibration");
  return {
    ...read(params, knobs, offered),
    // An empty `calibration=` means none: let the backend choose.
    calibration: calibration === "" ? null : calibration,
    rounds: Math.round(number(params, "rounds", 1, MOST_ROUNDS, 1)),
    over: params
      .getAll("part")
      .slice(0, MOST_PARTS - 1)
      .flatMap((part) => {
        const own = new URLSearchParams(part);
        const take = own.get("take");
        if (!take) return [];
        const returns = own.get("returns") === "freely" ? "freely" : "together";
        return [{ ...read(own, knobs, offered), take, at: number(own, "at", 0, MOST_ROUNDS, 0), returns }];
      }),
  };
}

function read(params: URLSearchParams, knobs: readonly Knob[], offered: readonly MappingChoice[]): PartSettings {
  // Only published names: an unknown one would have the whole piece refused.
  const served = new Set<string>(offered.map((m) => m.name));
  const mapping = (params.get("mapping") ?? "")
    .split(",")
    .map((name) => name.trim())
    .filter((name): name is Mapping => served.has(name));

  const chosen: Partial<Record<KnobName, number>> = {};
  for (const knob of knobs) {
    const value = number(params, knob.name, knob.min, knob.max, knob.default);
    if (value !== knob.default) chosen[knob.name] = value;
  }
  return {
    mapping: mapping.length > 0 ? mapping : INITIAL_SETTINGS.mapping,
    knobs: chosen,
    trim: readTrim(params.get("trim")),
    path: readPath(params.get("path")),
    level: number(params, "level", 0, 1, 1),
    muted: params.get("muted") === "true",
  };
}

/** Nearer to an end of a take than this, in seconds, is that end. */
const END_S = 0.1;

/** What to play of a take, as a setting: nothing to say where that is all of it. */
export function trimTo({ fromS, toS }: Stretch, { durationS }: Pick<RecordingMeta, "durationS">): Stretch | null {
  const [from, to] = [Math.max(0, fromS), Math.min(durationS, toS)].map((moment) => Number(moment.toFixed(2)));
  if (from === undefined || to === undefined || (from < END_S && to > durationS - END_S)) return null;
  return { fromS: from, toS: to };
}

/** A stretch of a take as an address has it, `0.3_44.8`, or nothing where that is none. */
function readTrim(said: string | null): Stretch | null {
  const [fromS = NaN, toS = NaN, more] = (said ?? "").split("_").map((moment) => (moment === "" ? NaN : Number(moment)));
  return more === undefined && fromS >= 0 && toS > fromS && Number.isFinite(toS) ? { fromS, toS } : null;
}

/** A number from a query, no further than it may go, or `otherwise` where there is none. */
function number(params: URLSearchParams, name: string, min: number, max: number, otherwise: number): number {
  const said = params.get(name);
  const value = said === null || said === "" ? NaN : Number(said);
  return Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : otherwise;
}

/** What the address of a take's page says: the piece, and beside it how that is listened to. */
export interface Address {
  /** The settings, as {@link settingsQuery} writes them. */
  readonly settings: string;
  /** From the music alone at 0 to the recordings it was made from alone at 1. */
  readonly blend: number;
  /** What the piece is compared with, another whole settings string, where a link says so. */
  readonly before: string | null;
}

/** The query string of an address, without the leading `?`. */
export function writeAddress({ settings, blend, before }: Address): string {
  const query = new URLSearchParams(settings);
  if (blend > 0) query.set("blend", String(blend));
  if (before !== null) query.set("before", before);
  return query.toString();
}

/** What an address says: the inverse of {@link writeAddress}, and as wary as {@link parseSettings}. */
export function readAddress(query: string): Address {
  const link = new URLSearchParams(query);
  const address = { blend: number(link, "blend", 0, 1, 0), before: link.get("before") };
  // Neither is a setting, and what is left over may be none at all.
  link.delete("blend");
  link.delete("before");
  return { ...address, settings: link.toString() };
}

/** Every part, the first one first. */
export function parts(settings: Settings): readonly PartSettings[] {
  return [settings, ...settings.over];
}

/** The settings with part `which` changed; 0 is the first. */
export function withPart(
  settings: Settings,
  which: number,
  change: <P extends PartSettings>(part: P) => P,
): Settings {
  if (which === 0) return change(settings);
  return { ...settings, over: settings.over.map((part, i) => (i + 1 === which ? change(part) : part)) };
}

/** The settings with something changed that only a part over the first has. */
export function withJoined(
  settings: Settings,
  which: number,
  change: Partial<Pick<Joined, "at" | "returns">>,
): Settings {
  return { ...settings, over: settings.over.map((part, i) => (i + 1 === which ? { ...part, ...change } : part)) };
}

/** What to ask for to hear part `which`: nothing about how loud it is, which is settled here. */
export function onlyPart(settings: Settings, which: number): Settings {
  const plain = { level: 1, muted: false };
  const joined = settings.over[which - 1];
  return { ...settings, ...plain, over: joined ? [{ ...joined, ...plain }] : [] };
}

/**
 * The gain on each part that keeps them as loud against each other as asked, and all of
 * them together as loud as one alone. A muted one counts, so that the others stay as
 * they were. The backend's `balance` is the same.
 */
export function gains(settings: Settings): number[] {
  const all = parts(settings);
  const together = Math.hypot(...all.map((part) => part.level));
  return all.map((part) => (part.muted || together === 0 ? 0 : part.level / together));
}

/** The value a knob currently has: what was chosen, or what it starts at. */
export function knobValue(part: Manner, knob: Knob): number {
  return part.knobs[knob.name] ?? knob.default;
}

/**
 * A part with one knob moved. Moving it back to its default removes it, so undoing
 * leaves the settings of a knob never touched.
 */
export function withKnob<P extends Manner>(part: P, knob: Knob, value: number): P {
  const knobs = { ...part.knobs };
  if (value === knob.default) delete knobs[knob.name];
  else knobs[knob.name] = value;
  return { ...part, knobs };
}

/**
 * A part with these mappings asked for. Two that make the same material cannot sound
 * together, so the one just turned on takes its rival's place. None at all is a person
 * between two taps and not a request for silence.
 */
export function withMappings<P extends Manner>(
  part: P,
  asked: readonly Mapping[],
  offered: readonly MappingChoice[],
): P {
  const makes = (name: Mapping): string | undefined => offered.find((m) => m.name === name)?.makes;
  const added = asked.filter((name) => !part.mapping.includes(name));
  const mapping = asked.filter(
    (name) => added.includes(name) || !added.some((other) => makes(other) === makes(name)),
  );
  return mapping.length > 0 ? { ...part, mapping } : part;
}

/** The knobs that do anything to the mappings playing. */
export function audible(part: Manner, knobs: readonly Knob[]): readonly Knob[] {
  return knobs.filter((knob) => knob.mappings.some((m) => part.mapping.includes(m)));
}

/**
 * Somewhere nobody has been: other mappings, and every main knob moved. Mostly
 * within reach of where it starts, since a room is easier to like than twelve
 * voices at two and a half times the speed.
 */
export function surprise(
  knobs: readonly Knob[],
  offered: readonly MappingChoice[],
  random: () => number,
): Manner {
  const pick = <T>(from: readonly T[]): T | undefined => from[Math.floor(random() * from.length)];
  const texture = pick(offered.filter((m) => m.makes === "texture"));
  const bells = offered.find((m) => m.makes === "events");
  // Texture alone half the time, bells alone or both the rest of it.
  const roll = random();
  const chosen = [roll < 0.8 ? texture : undefined, roll > 0.5 ? bells : undefined];
  const mapping = chosen.filter((m) => m !== undefined).map((m) => m.name);
  const start: Manner = { mapping: mapping.length > 0 ? mapping : INITIAL_SETTINGS.mapping, knobs: {} };
  return audible(start, knobs)
    .filter((knob) => knob.primary)
    .reduce((manner, knob) => {
      // Three rolls averaged stay near the middle; the middle is where it starts.
      const wander = (random() + random() + random()) * (2 / 3) - 1;
      const room = wander < 0 ? knob.default - knob.min : knob.max - knob.default;
      const value = knob.default + wander * room;
      const steps = Math.round((value - knob.min) / knob.step);
      return withKnob(manner, knob, onGrid(knob, steps));
    }, start);
}

/** The value `steps` from the bottom of a knob's range, as a slider would write it. */
function onGrid(knob: Knob, steps: number): number {
  const value = Math.min(knob.max, knob.min + steps * knob.step);
  // 0.15000000000000002 is a longer link and no other sound.
  return Number(value.toFixed(4));
}
