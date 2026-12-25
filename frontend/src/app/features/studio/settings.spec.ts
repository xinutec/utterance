import { describe, expect, it } from "vitest";

import type { Knob, KnobName, MappingChoice } from "../../models";
import {
  INITIAL_SETTINGS,
  type Settings,
  audible,
  knobValue,
  parseSettings,
  settingsQuery,
  surprise,
  withKnob,
  withMappings,
} from "./settings";

const knob = (name: KnobName, value: number, rest: Partial<Knob> = {}): Knob => ({
  name,
  label: name,
  ends: ["low", "high"],
  min: 0,
  max: 2,
  step: 0.05,
  unit: "",
  default: value,
  about: "",
  group: "harmony",
  mappings: ["field", "tonnetz", "notes"],
  primary: true,
  ...rest,
});

const BIND = knob("bind", 1);
const DRIFT = knob("drift", 0.25);
const KNOBS = [BIND, DRIFT];

/** What the backend publishes, standing in for a live `/api/controls`. */
const MAPPINGS: MappingChoice[] = [
  { name: "field", label: "Field", makes: "texture", about: "" },
  { name: "tonnetz", label: "Lattice", makes: "texture", about: "" },
  { name: "notes", label: "Notes", makes: "events", about: "" },
];

describe("settingsQuery", () => {
  it("asks for the mapping and nothing else when nothing has been moved", () => {
    expect(settingsQuery(INITIAL_SETTINGS, KNOBS)).toBe("mapping=field");
  });

  it("carries only the knobs that were moved", () => {
    const moved = withKnob(INITIAL_SETTINGS, BIND, 0);
    expect(settingsQuery(moved, KNOBS)).toBe("mapping=field&bind=0");
  });

  it("puts the knobs in the order the backend published them", () => {
    // Two people who made the same choices must produce the same URL, or
    // comparing two renders means comparing two strings that only look
    // different.
    const a = withKnob(withKnob(INITIAL_SETTINGS, DRIFT, 1), BIND, 0);
    const b = withKnob(withKnob(INITIAL_SETTINGS, BIND, 0), DRIFT, 1);
    expect(settingsQuery(a, KNOBS)).toBe(settingsQuery(b, KNOBS));
    expect(settingsQuery(a, KNOBS)).toBe("mapping=field&bind=0&drift=1");
  });

  it("names the calibration take only when one was chosen", () => {
    const chosen: Settings = { ...INITIAL_SETTINGS, calibration: "abc123" };
    expect(settingsQuery(chosen, KNOBS)).toBe("mapping=field&calibration=abc123");
  });

  it("joins several mappings the way the backend parses them", () => {
    const both: Settings = { ...INITIAL_SETTINGS, mapping: ["field", "notes"] };
    expect(settingsQuery(both, KNOBS)).toBe("mapping=field%2Cnotes");
  });
});

describe("withKnob", () => {
  it("forgets a knob put back where it started", () => {
    // Otherwise exploring and then undoing leaves a URL that differs from the
    // one never touched, and two identical renders look like two different ones.
    const there = withKnob(INITIAL_SETTINGS, BIND, 0.5);
    const back = withKnob(there, BIND, BIND.default);
    expect(back.knobs).toEqual({});
    expect(settingsQuery(back, KNOBS)).toBe(settingsQuery(INITIAL_SETTINGS, KNOBS));
  });

  it("leaves the other choices alone", () => {
    const settings: Settings = { ...INITIAL_SETTINGS, calibration: "abc123" };
    expect(withKnob(settings, BIND, 0).calibration).toBe("abc123");
  });
});

describe("knobValue", () => {
  it("falls back to what the backend says the knob starts at", () => {
    expect(knobValue(INITIAL_SETTINGS, DRIFT)).toBe(0.25);
    expect(knobValue(withKnob(INITIAL_SETTINGS, DRIFT, 2), DRIFT)).toBe(2);
  });
});

describe("parseSettings", () => {
  it("reads back exactly what settingsQuery wrote", () => {
    // The property the whole feature rests on: a comparison someone shares is
    // the comparison the other person hears. Anything asymmetric here is two
    // people listening to two different things while believing otherwise.
    const settings: Settings = {
      mapping: ["tonnetz"],
      calibration: "3c42eea98f207a41",
      knobs: { bind: 0, drift: 0.5 },
    };
    expect(parseSettings(settingsQuery(settings, KNOBS), KNOBS, MAPPINGS)).toEqual(settings);
  });

  it("leaves a link alone when it is opened and written straight back", () => {
    // A knob at its default is dropped, so reading and re-writing is a fixed
    // point. Without it, opening a shared link would rewrite the address bar
    // into a longer URL saying the same thing.
    const link = "mapping=tonnetz&bind=0";
    expect(settingsQuery(parseSettings(link, KNOBS, MAPPINGS), KNOBS)).toBe(link);
  });

  it("drops a knob nobody published", () => {
    // A URL is input from outside. An unknown name means a stale link or a
    // typo, and passing it through would send the backend a parameter it
    // rejects — losing the whole comparison over one word.
    const parsed = parseSettings("mapping=field&nonsense=3", KNOBS, MAPPINGS);
    expect(parsed.knobs).toEqual({});
  });

  it("drops a value that is not a number", () => {
    expect(parseSettings("mapping=field&bind=loud", KNOBS, MAPPINGS).knobs).toEqual({});
  });

  it("clamps a value outside the published range", () => {
    // Rather than dropping it: someone who wrote bind=5 meant the top of the
    // range, and a slider that cannot show what is playing is the failure the
    // knob table exists to prevent.
    expect(parseSettings("mapping=field&bind=5", KNOBS, MAPPINGS).knobs).toEqual({ bind: 2 });
    expect(parseSettings("mapping=field&drift=-1", KNOBS, MAPPINGS).knobs).toEqual({ drift: 0 });
  });

  it("falls back to the default mapping rather than to silence", () => {
    expect(parseSettings("", KNOBS, MAPPINGS).mapping).toEqual(INITIAL_SETTINGS.mapping);
    expect(parseSettings("mapping=", KNOBS, MAPPINGS).mapping).toEqual(INITIAL_SETTINGS.mapping);
  });

  it("keeps several mappings", () => {
    expect(parseSettings("mapping=field,notes", KNOBS, MAPPINGS).mapping).toEqual([
      "field",
      "notes",
    ]);
  });

  it("drops a mapping the backend does not serve, and keeps the rest", () => {
    // The render route answers an unknown name with a 400, so passing one
    // through would leave a listener with no comparison at all for one bad
    // character, rather than the half they could have heard.
    expect(parseSettings("mapping=field,compose", KNOBS, MAPPINGS).mapping).toEqual(["field"]);
    expect(parseSettings("mapping=compose", KNOBS, MAPPINGS).mapping).toEqual(
      INITIAL_SETTINGS.mapping,
    );
  });
});

describe("withMappings", () => {
  const playing = (...mapping: Settings["mapping"]): Settings => ({ ...INITIAL_SETTINGS, mapping });

  it("puts one texture in the place of the other, and leaves the bells ringing", () => {
    // Two that make the same thing cannot sound together, and being refused for
    // tapping the second would be an odd way to say so.
    const both = playing("field", "notes");
    expect(withMappings(both, ["field", "notes", "tonnetz"], MAPPINGS).mapping).toEqual([
      "notes",
      "tonnetz",
    ]);
  });

  it("adds bells to a texture and takes them away", () => {
    expect(withMappings(playing("field"), ["field", "notes"], MAPPINGS).mapping).toEqual([
      "field",
      "notes",
    ]);
    expect(withMappings(playing("field", "notes"), ["field"], MAPPINGS).mapping).toEqual(["field"]);
  });

  it("goes on playing when the last one is turned off", () => {
    expect(withMappings(playing("field"), [], MAPPINGS).mapping).toEqual(["field"]);
  });
});

describe("audible", () => {
  it("offers only what the mappings playing listen to", () => {
    const ring = knob("ring", 1, { mappings: ["notes"] });
    expect(audible(INITIAL_SETTINGS, [BIND, ring])).toEqual([BIND]);
    expect(audible({ ...INITIAL_SETTINGS, mapping: ["field", "notes"] }, [BIND, ring])).toEqual([
      BIND,
      ring,
    ]);
  });
});

describe("surprise", () => {
  /** A die that rolls the same every time it is thrown in the same order. */
  const die = (seed: number) => () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };

  it("lands somewhere a link could: on published names, in range, on the grid", () => {
    const hidden = knob("hold", 1, { primary: false });
    for (let seed = 1; seed < 300; seed++) {
      const settings = surprise([...KNOBS, hidden], MAPPINGS, die(seed));
      const written = settingsQuery(settings, KNOBS);
      expect(settingsQuery(parseSettings(written, KNOBS, MAPPINGS), KNOBS)).toBe(written);
      // What nobody sees moving, it leaves alone.
      expect(settings.knobs.hold).toBeUndefined();
      const textures = settings.mapping.filter((m) => m !== "notes");
      expect(settings.mapping.length).toBeGreaterThan(0);
      expect(textures.length).toBeLessThanOrEqual(1);
    }
  });

  it("is a surprise", () => {
    const seen = new Set(
      Array.from({ length: 40 }, (_, i) => settingsQuery(surprise(KNOBS, MAPPINGS, die(i + 1)), KNOBS)),
    );
    expect(seen.size).toBeGreaterThan(30);
  });
});
