import { describe, expect, it } from "vitest";

import held from "../../../../../tests/map.json";
import type { Knob, MappingChoice, Sheets } from "../../models";
import { type Manner, parseSettings } from "./settings";
import { SoundMap } from "./sound-map";

/** The table as the backend has it, and what its own map makes of some places. */
const KNOBS = held.knobs as unknown as readonly Knob[];
const MAPPINGS: MappingChoice[] = [
  { name: "field", label: "Flow", makes: "texture", about: "" },
  { name: "tonnetz", label: "Chords", makes: "texture", about: "" },
  { name: "notes", label: "Bells", makes: "events", about: "" },
];
const read = (settings: string): Manner => parseSettings(settings, KNOBS, MAPPINGS);
const map = new SoundMap(
  { knobs: KNOBS, mappings: MAPPINGS, map: held.sheets as unknown as Sheets },
  held.moods.map((mood) => read(mood.settings)),
);

describe("the map", () => {
  it("has everything where the backend has it", () => {
    for (const { settings, at } of held.places) {
      const [right, up] = map.place(read(settings));
      expect(right, settings).toBeCloseTo(at[0] ?? NaN, 5);
      expect(up, settings).toBeCloseTo(at[1] ?? NaN, 5);
    }
  });

  it("sounds the same at every place as the backend's", () => {
    expect(held.sounds.length).toBeGreaterThan(40);
    for (const { mapping, own, at, knobs } of held.sounds) {
      const start = read(`mapping=${mapping}`);
      const sound = map.sound([at[0] ?? NaN, at[1] ?? NaN], start, own ? read(own) : null);
      const said = Object.entries(knobs).map(([name, value]) => {
        const knob = KNOBS.find((k) => k.name === name);
        return [name, sound.knobs[knob?.name ?? "bind"] ?? knob?.default, value];
      });
      for (const [name, here, there] of said) {
        expect(here, `${name} at ${at.join(", ")} with ${mapping} ${own}`).toBeCloseTo(Number(there), 4);
      }
    }
  });

  it("leaves alone what is no part of how it sounds, and what does nothing there", () => {
    const start = read("mapping=field&bind=0&height=1&ring=5");
    const { knobs } = map.sound([0.3, 0.7], start, null);
    expect(knobs).toMatchObject({ bind: 0, height: 1, ring: 5 });
  });
});
