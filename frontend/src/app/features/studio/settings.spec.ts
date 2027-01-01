import { describe, expect, it } from "vitest";

import type { Knob, KnobName, MappingChoice } from "../../models";
import {
  type Address,
  INITIAL_SETTINGS,
  type Joined,
  MOST_PARTS,
  type Settings,
  audible,
  gains,
  knobValue,
  mostRounds,
  onlyPart,
  parseSettings,
  readAddress,
  settingsQuery,
  surprise,
  trimTo,
  withKnob,
  withMappings,
  withPart,
  writeAddress,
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
  scale: "even",
  carries: null,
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

/** Bells over the first part, in their own time. */
const BELLS: Joined = {
  take: "5eb839cf530b5bcb",
  mapping: ["notes"],
  knobs: { drift: 0.5 },
  trim: null,
  path: null,
  level: 0.7,
  muted: false,
  at: 0.25,
  returns: "freely",
};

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
      trim: { fromS: 0.3, toS: 44.8 },
      path: [
        { when: 0, place: [0.25, 0.5] },
        { when: 1, place: [0.75, 1] },
      ],
      level: 0.8,
      muted: true,
      rounds: 6,
      over: [BELLS, { ...BELLS, at: 0, level: 1, returns: "together", knobs: {}, trim: { fromS: 0, toS: 12 } }],
    };
    expect(parseSettings(settingsQuery(settings, KNOBS), KNOBS, MAPPINGS)).toEqual(settings);
  });

  it("plays all of a take where a link asks for no stretch of it", () => {
    const said = (trim: string): unknown => parseSettings(`mapping=field&trim=${trim}`, KNOBS, MAPPINGS).trim;
    expect(said("2_3.5")).toEqual({ fromS: 2, toS: 3.5 });
    for (const nonsense of ["", "_", "3", "_3", "3_", "9_3", "3_3", "-1_4", "1_Infinity", "a_b", "1_2_3"]) {
      expect(said(nonsense), nonsense).toBeNull();
    }
  });

  it("leaves out a part of no take, and more than there can be", () => {
    const part = `part=${encodeURIComponent("take=a&mapping=field")}`;
    expect(parseSettings("mapping=field&part=mapping%3Dfield", KNOBS, MAPPINGS).over).toEqual([]);
    const crowd = Array.from({ length: 20 }, () => part).join("&");
    expect(parseSettings(crowd, KNOBS, MAPPINGS).over).toHaveLength(MOST_PARTS - 1);
  });

  it("holds what a link says about time and loudness to what there can be", () => {
    const part = encodeURIComponent("take=a&at=-3&level=9&returns=whenever");
    const { rounds, over } = parseSettings(`rounds=1e9&part=${part}`, KNOBS, MAPPINGS);
    expect(rounds).toBe(100);
    expect(over[0]).toMatchObject({ at: 0, level: 1, returns: "together" });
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

describe("the address", () => {
  const settings = "mapping=tonnetz&bind=0";

  it("reads back what was written, each thing beside the settings and none of them one", () => {
    const address: Address = { settings, blend: 0.4, before: "mapping=field&drift=1" };
    const written = writeAddress(address);
    expect(written).toBe("mapping=tonnetz&bind=0&blend=0.4&before=mapping%3Dfield%26drift%3D1");
    expect(readAddress(written)).toEqual(address);
  });

  it("is the settings and nothing more, for the music alone", () => {
    expect(writeAddress({ settings, blend: 0, before: null })).toBe(settings);
    expect(readAddress(settings)).toEqual({ settings, blend: 0, before: null });
  });

  it("holds the blend to what there can be", () => {
    expect(["7", "-1", "loud", ""].map((said) => readAddress(`blend=${said}`).blend)).toEqual([1, 0, 0, 0]);
  });
});

describe("parts", () => {
  const settings: Settings = { ...INITIAL_SETTINGS, rounds: 6, over: [BELLS] };

  it("changes one and leaves the other alone", () => {
    const first = withPart(settings, 0, (part) => withKnob(part, BIND, 0));
    expect(first.knobs).toEqual({ bind: 0 });
    expect(first.over).toEqual([BELLS]);
    const second = withPart(settings, 1, (part) => withKnob(part, BIND, 0));
    expect(second.knobs).toEqual({});
    expect(second.over[0]).toEqual({ ...BELLS, knobs: { drift: 0.5, bind: 0 } });
  });

  it("asks for the same when only how loud it is has changed", () => {
    const query = (from: Settings, which: number): string => settingsQuery(onlyPart(from, which), KNOBS);
    const softer = withPart(settings, 1, (part) => ({ ...part, level: 0.2, muted: true }));
    for (const which of [0, 1]) expect(query(softer, which)).toBe(query(settings, which));
    // And the first does not depend on what is played over it.
    expect(query(settings, 0)).toBe("mapping=field&rounds=6");
  });

  it("is as loud together as one alone, and muting one leaves the others as they were", () => {
    const [first = 0, second = 0] = gains(settings);
    expect(first ** 2 + second ** 2).toBeCloseTo(1);
    expect(second / first).toBeCloseTo(0.7);
    expect(gains({ ...settings, muted: true })).toEqual([0, second]);
    expect(gains(INITIAL_SETTINGS)).toEqual([1]);
  });
});

describe("mostRounds", () => {
  it("is what fits in half an hour, and once at least", () => {
    expect(mostRounds(22.5)).toBe(80);
    expect(mostRounds(1)).toBe(100);
    expect(mostRounds(4000)).toBe(1);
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
      const settings = { ...INITIAL_SETTINGS, ...surprise([...KNOBS, hidden], MAPPINGS, die(seed)) };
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
      Array.from({ length: 40 }, (_, i) => {
        const somewhere = surprise(KNOBS, MAPPINGS, die(i + 1));
        return settingsQuery({ ...INITIAL_SETTINGS, ...somewhere }, KNOBS);
      }),
    );
    expect(seen.size).toBeGreaterThan(30);
  });
});

describe("trimTo", () => {
  const take = { durationS: 20.05 };

  it("says a stretch of a take in hundredths of a second, and no more than there is", () => {
    expect(trimTo({ fromS: 1.23456, toS: 9.999 }, take)).toEqual({ fromS: 1.23, toS: 10 });
    expect(trimTo({ fromS: 3, toS: 60 }, take)).toEqual({ fromS: 3, toS: 20.05 });
  });

  it("says nothing of all of it, or a hair less", () => {
    expect(trimTo({ fromS: 0, toS: 20.05 }, take)).toBeNull();
    expect(trimTo({ fromS: 0, toS: 20 }, take)).toBeNull();
    expect(trimTo({ fromS: 0, toS: 19.9 }, take)).not.toBeNull();
  });
});
