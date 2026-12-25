/**
 * What a listener has chosen, and the query string that carries it: one settings
 * string is a link, a mood, a kept version and a request, all the same.
 */

import type { Knob, KnobName, Mapping, MappingChoice } from "../../models";

/** Every choice a piece depends on, beyond which take it is made from. */
export interface Settings {
  /** Mappings to hear; never empty. */
  readonly mapping: readonly Mapping[];
  /** Take the scale comes from, or `null` to let the backend choose. */
  readonly calibration: string | null;
  /**
   * Knob values by name, only those moved from their default, so a link says
   * exactly what changed.
   */
  readonly knobs: Readonly<Partial<Record<KnobName, number>>>;
}

/** Where a listener starts, before the backend has said anything. */
export const INITIAL_SETTINGS: Settings = { mapping: ["field"], calibration: null, knobs: {} };

/**
 * The query string of these settings, without the leading `?`, in a fixed order so
 * that the same choices are always the same string.
 */
export function settingsQuery(settings: Settings, knobs: readonly Knob[]): string {
  const query = new URLSearchParams();
  query.set("mapping", settings.mapping.join(","));
  if (settings.calibration) query.set("calibration", settings.calibration);
  for (const knob of knobs) {
    const value = settings.knobs[knob.name];
    if (value !== undefined) query.set(knob.name, String(value));
  }
  return query.toString();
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

  // Only published names: an unknown one would have the whole piece refused.
  const served = new Set<string>(offered.map((m) => m.name));
  const mapping = (params.get("mapping") ?? "")
    .split(",")
    .map((name) => name.trim())
    .filter((name): name is Mapping => served.has(name));

  const chosen: Partial<Record<KnobName, number>> = {};
  for (const knob of knobs) {
    const raw = params.get(knob.name);
    if (raw === null) continue;
    const value = Number(raw);
    if (!Number.isFinite(value)) continue;
    const clamped = Math.min(knob.max, Math.max(knob.min, value));
    if (clamped !== knob.default) chosen[knob.name] = clamped;
  }

  const calibration = params.get("calibration");
  return {
    mapping: mapping.length > 0 ? mapping : INITIAL_SETTINGS.mapping,
    // An empty `calibration=` means none: let the backend choose.
    calibration: calibration === "" ? null : calibration,
    knobs: chosen,
  };
}

/** The value a knob currently has: what was chosen, or what it starts at. */
export function knobValue(settings: Settings, knob: Knob): number {
  return settings.knobs[knob.name] ?? knob.default;
}

/**
 * The settings with one knob moved. Moving it back to its default removes it, so
 * undoing leaves the settings of a knob never touched.
 */
export function withKnob(settings: Settings, knob: Knob, value: number): Settings {
  const knobs = { ...settings.knobs };
  if (value === knob.default) delete knobs[knob.name];
  else knobs[knob.name] = value;
  return { ...settings, knobs };
}

/**
 * The settings with these mappings asked for. Two that make the same material cannot
 * sound together, so the one just turned on takes its rival's place. None at all is
 * a person between two taps and not a request for silence.
 */
export function withMappings(
  settings: Settings,
  asked: readonly Mapping[],
  offered: readonly MappingChoice[],
): Settings {
  const makes = (name: Mapping): string | undefined => offered.find((m) => m.name === name)?.makes;
  const added = asked.filter((name) => !settings.mapping.includes(name));
  const mapping = asked.filter(
    (name) => added.includes(name) || !added.some((other) => makes(other) === makes(name)),
  );
  return mapping.length > 0 ? { ...settings, mapping } : settings;
}

/** The knobs that do anything to the mappings playing. */
export function audible(settings: Settings, knobs: readonly Knob[]): readonly Knob[] {
  return knobs.filter((knob) => knob.mappings.some((m) => settings.mapping.includes(m)));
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
): Settings {
  const pick = <T>(from: readonly T[]): T | undefined => from[Math.floor(random() * from.length)];
  const texture = pick(offered.filter((m) => m.makes === "texture"));
  const bells = offered.find((m) => m.makes === "events");
  // Texture alone half the time, bells alone or both the rest of it.
  const roll = random();
  const chosen = [roll < 0.8 ? texture : undefined, roll > 0.5 ? bells : undefined];
  const mapping = chosen.filter((m) => m !== undefined).map((m) => m.name);
  const start: Settings = { ...INITIAL_SETTINGS, ...(mapping.length > 0 && { mapping }) };
  return audible(start, knobs)
    .filter((knob) => knob.primary)
    .reduce((settings, knob) => {
      // Three rolls averaged stay near the middle; the middle is where it starts.
      const wander = (random() + random() + random()) * (2 / 3) - 1;
      const room = wander < 0 ? knob.default - knob.min : knob.max - knob.default;
      const value = knob.default + wander * room;
      const steps = Math.round((value - knob.min) / knob.step);
      return withKnob(settings, knob, onGrid(knob, steps));
    }, start);
}

/** The value `steps` from the bottom of a knob's range, as a slider would write it. */
function onGrid(knob: Knob, steps: number): number {
  const value = Math.min(knob.max, knob.min + steps * knob.step);
  // 0.15000000000000002 is a longer link and no other sound.
  return Number(value.toFixed(4));
}
