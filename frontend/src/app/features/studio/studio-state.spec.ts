/**
 * What the studio does between a hand and a sound: which piece is asked for, which
 * answer is played, and what *before* and *undo* mean. None of it shows in a type, and
 * all of it is felt.
 */

import { signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { Subject, of, throwError } from "rxjs";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Player } from "../../audio/player";
import { ControlsStore } from "../../controls-store";
import type { Music } from "../../audio/music";
import type {
  Knob,
  MappingChoice,
  MoodChoice,
  Noticed,
  Part,
  RecordingMeta,
  Sheet,
  Sheets,
} from "../../models";
import { ApiError, RecordingsApi } from "../../recordings-api";
import { RecordingsStore } from "../../recordings-store";
import { Feedback } from "../../shared/feedback";
import { StudioState } from "./studio-state";

const SPACE: Knob = {
  name: "space",
  label: "Space",
  ends: ["Close", "Hall"],
  min: 0,
  max: 1,
  step: 0.05,
  unit: "%",
  default: 0.35,
  about: "",
  group: "tone",
  mappings: ["field", "tonnetz", "notes"],
  scale: "even",
  // Downward, and by all of the map.
  carries: { texture: [0, -2], bells: [0, -2] },
  primary: true,
};
/** To the right, and nothing else. */
const TONE: Knob = {
  ...SPACE,
  name: "tone",
  label: "Brightness",
  min: -1,
  default: 0,
  carries: { texture: [2, 0], bells: [2, 0] },
};
const SHEET: Sheet = { middle: [1, -1], half: [1, 1] };
const MAPPINGS: MappingChoice[] = [
  { name: "field", label: "Flow", makes: "texture", about: "" },
  { name: "tonnetz", label: "Chords", makes: "texture", about: "" },
  { name: "notes", label: "Bells", makes: "events", about: "" },
];
const MOODS = [
  { name: "Choir", about: "", settings: "mapping=tonnetz&space=0.5" },
  { name: "Drone", about: "", settings: "mapping=field&space=1" },
];

const BELLS: MoodChoice = { name: "High bells", about: "", settings: "mapping=notes&space=0.8" };

/** A part of twenty seconds that knows what it was asked for, which is all that matters here. */
const partOf = (query: string): Part => ({ query, roundS: 20, durationS: 20 }) as unknown as Part;
const queryOf = (part: Part | undefined): unknown => (part as unknown as { query: string } | undefined)?.query;

function setUp() {
  /** Every request for a part, answered when the test says so. */
  const asked: { query: string; answer: Subject<Part> }[] = [];
  const api = {
    part: vi.fn((_: string, query: string) => {
      const answer = new Subject<Part>();
      asked.push({ query, answer });
      return answer;
    }),
    difference: vi.fn(() => of<Noticed>({ verdict: "clear", words: ["brighter"] })),
    kept: vi.fn(() => of([])),
    keep: vi.fn((_: string, name: string, settings: string) => of([{ name, settings, keptAtMs: 1 }])),
  };
  const played: Music[] = [];
  const player = {
    load: vi.fn((music: Music) => played.push(music)),
    now: () => 0,
    durationS: signal(10),
    playing: signal(false),
    at: signal(0),
    loops: signal(true),
    /** Rounds of the first part gone by, which here is a clock the test sets. */
    gone: signal(0),
    rounds: (): number => player.gone(),
    seek: vi.fn(() => {
      player.gone.set(0);
    }),
    play: vi.fn(() => {
      player.playing.set(true);
      return Promise.resolve();
    }),
  };
  const controls = {
    knobs: signal([SPACE, TONE]),
    mappings: signal(MAPPINGS),
    moods: signal(MOODS),
    roles: signal([BELLS]),
    map: signal<Sheets>({ texture: SHEET, bells: SHEET }),
  };
  const feedback = { tell: vi.fn() };
  /** Of all the takes there are, one is known here: somebody who begins late. */
  const store = {
    take: (id: string) => (id === "late" ? { id, durationS: 20, voice: { fromS: 1, toS: 18 } } : undefined),
  };
  TestBed.configureTestingModule({
    providers: [
      StudioState,
      { provide: Feedback, useValue: feedback },
      { provide: RecordingsApi, useValue: api },
      { provide: Player, useValue: player },
      { provide: ControlsStore, useValue: controls },
      { provide: RecordingsStore, useValue: store },
    ],
  });
  const state = TestBed.inject(StudioState);
  const answer = (index: number): void => {
    const request = asked[index];
    request?.answer.next(partOf(request.query));
    request?.answer.complete();
    TestBed.tick();
  };
  const turn = (value: number): void => {
    state.turn(SPACE, value);
    TestBed.tick();
  };
  const heard = (which = 0): unknown => queryOf(played.at(-1)?.[which]?.part);
  const refuse = (index: number, code: "not_found" | "storage_io"): void => {
    asked[index]?.answer.error(new ApiError({ kind: "rejected", code, message: code }));
    TestBed.tick();
  };
  /** Be so many rounds into the piece. */
  const go = (rounds: number): void => {
    player.gone.set(rounds);
    player.at.update((at) => at + 1);
    TestBed.tick();
  };
  return { state, api, asked, played, player, answer, refuse, feedback, turn, heard, go };
}

beforeEach(() => {
  vi.useFakeTimers();
  localStorage.clear();
});
afterEach(() => {
  vi.useRealTimers();
  TestBed.resetTestingModule();
});

describe("opening a take", () => {
  it("starts with the first mood, then where it was left, and always with what a link says", () => {
    const { state, turn } = setUp();
    state.open("a", "", null);
    expect(state.query()).toBe("mapping=tonnetz&space=0.5");
    turn(0.8);
    state.open("b", "", null);
    expect(state.query()).toBe("mapping=tonnetz&space=0.5");
    state.open("a", "", null);
    expect(state.query()).toBe("mapping=tonnetz&space=0.8");
    state.open("a", "mapping=field", null);
    expect(state.query()).toBe("mapping=field");
  });

  it("starts one that nobody has opened from where its voice begins, and leaves it at that", () => {
    const { state } = setUp();
    state.open("late", "mapping=field", null);
    expect(state.query()).toBe("mapping=field");
    localStorage.clear();
    state.open("late", "", null);
    expect(state.query()).toBe("mapping=tonnetz&space=0.5&trim=1_18");
    expect(state.changed()).toBe(false);
    // Whoever wants all of it has it from then on.
    state.trim(0, null);
    TestBed.tick();
    state.open("late", "", null);
    expect(state.query()).toBe("mapping=tonnetz&space=0.5");
  });

  it("takes both sides of a comparison from a link", () => {
    const { state } = setUp();
    state.open("a", "mapping=field", "mapping=tonnetz&space=0");
    expect(state.write(state.before())).toBe("mapping=tonnetz&space=0");
    expect(state.changed()).toBe(true);
  });
});

describe("moving a slider", () => {
  it("asks for one piece at a time, and next for where the hand is by then", () => {
    // Every step asked for and dropped again would leave a moving hand hearing
    // nothing change until it stopped.
    const { state, asked, answer, turn, heard } = setUp();
    state.open("a", "mapping=field", null);
    TestBed.tick();
    answer(0);
    for (const value of [0.4, 0.5, 0.6, 0.7]) turn(value);
    expect(asked.map((a) => a.query)).toEqual(["mapping=field", "mapping=field&space=0.4"]);
    answer(1);
    // Overtaken, and still nearer the hand than what was playing.
    expect(heard()).toBe("mapping=field&space=0.4");
    expect(asked.at(-1)?.query).toBe("mapping=field&space=0.7");
    answer(2);
    expect(heard()).toBe("mapping=field&space=0.7");
    expect(asked).toHaveLength(3);
  });

  it("does not play a late answer over a piece it already had", () => {
    const { state, answer, turn, heard } = setUp();
    state.open("a", "mapping=field", null);
    TestBed.tick();
    answer(0);
    turn(0.9);
    // Back where it was while the request is out: that piece is at hand.
    turn(0.35);
    expect(heard()).toBe("mapping=field");
    answer(1);
    expect(heard()).toBe("mapping=field");
  });

  it("is one step to take back, however many events a drag is", () => {
    const { state, turn } = setUp();
    state.open("a", "mapping=field", null);
    for (const value of [0.4, 0.5, 0.6]) turn(value);
    vi.advanceTimersByTime(2000);
    for (const value of [0.7, 0.8]) turn(value);
    state.undo();
    expect(state.query()).toBe("mapping=field&space=0.6");
    state.undo();
    expect(state.query()).toBe("mapping=field");
    expect(state.canUndo()).toBe(false);
  });

  it("does not come back, once taken back, when the take is opened again", () => {
    const { state, turn } = setUp();
    state.open("a", "mapping=field", null);
    turn(0.4);
    state.undo();
    state.open("a", "", null);
    expect(state.query()).toBe("mapping=field");
  });
});

describe("before and now", () => {
  it("compares with the mood it was changed from, and answers from memory", () => {
    const { state, asked, answer, turn, heard } = setUp();
    state.open("a", "", null);
    TestBed.tick();
    answer(0);
    expect(state.changed()).toBe(false);
    turn(0.9);
    answer(1);
    state.hearingBefore.set(true);
    TestBed.tick();
    expect(heard()).toBe("mapping=tonnetz&space=0.5");
    state.hearingBefore.set(false);
    TestBed.tick();
    expect(heard()).toBe("mapping=tonnetz&space=0.9");
    expect(asked).toHaveLength(2);
  });

  it("comes back to now when something is turned", () => {
    const { state, turn } = setUp();
    state.open("a", "mapping=field", null);
    turn(0.9);
    state.hearingBefore.set(true);
    turn(0.8);
    expect(state.hearingBefore()).toBe(false);
  });

  it("undoes a mood together with what it was to be compared with", () => {
    const { state, turn } = setUp();
    state.open("a", "mapping=field", null);
    turn(0.9);
    state.pickUp(state.read("mapping=tonnetz"));
    expect(state.changed()).toBe(false);
    state.undo();
    expect(state.query()).toBe("mapping=field&space=0.9");
    expect(state.write(state.before())).toBe("mapping=field");
  });

  it("says what a listener would notice once the hand is still, and nothing when nothing differs", () => {
    const { state, api, turn } = setUp();
    state.open("a", "mapping=field", null);
    for (const value of [0.4, 0.5, 0.6]) turn(value);
    expect(api.difference).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1000);
    expect(api.difference).toHaveBeenCalledTimes(1);
    expect(state.noticed()?.words).toEqual(["brighter"]);
    turn(0.35);
    vi.advanceTimersByTime(1000);
    expect(state.noticed()).toBeNull();
  });

  it("compares with what was kept from the moment it is kept", () => {
    const { state, turn } = setUp();
    state.open("a", "mapping=field", null);
    turn(0.9);
    const done = vi.fn();
    state.keep("Evening", done);
    expect(done).toHaveBeenCalledWith(null);
    expect(state.kept()[0]?.settings).toBe("mapping=field&space=0.9");
    expect(state.changed()).toBe(false);
  });
});

describe("parts", () => {
  const LAYERED = `mapping=field&rounds=6&part=${encodeURIComponent("take=b&mapping=notes&level=0.7")}`;
  const FIRST = "mapping=field&rounds=6";
  const SECOND = `${FIRST}&part=${encodeURIComponent("take=b&mapping=notes")}`;
  /** Somebody who sings from the third second to the thirty-third, and is slow to stop. */
  const take = { id: "c", durationS: 41, voice: { fromS: 3, toS: 33 } } as unknown as RecordingMeta;

  function playing() {
    const all = setUp();
    all.state.open("a", LAYERED, null);
    TestBed.tick();
    all.answer(0);
    all.answer(1);
    return all;
  }

  it("are asked for one by one, and heard once all of them are there", () => {
    const { state, asked, played, answer } = setUp();
    state.open("a", LAYERED, null);
    TestBed.tick();
    expect(asked.map((a) => decodeURIComponent(a.query))).toEqual([FIRST, SECOND].map(decodeURIComponent));
    answer(0);
    expect(played).toHaveLength(0);
    answer(1);
    expect(played).toHaveLength(1);
    expect(played[0]?.map(({ take, gain }) => [take, gain.toFixed(2)])).toEqual([
      ["a", "0.82"],
      ["b", "0.57"],
    ]);
  });

  it("goes on with the one that did not change", () => {
    const { state, asked, played, answer, turn } = playing();
    state.select(1);
    turn(0.9);
    expect(asked).toHaveLength(3);
    answer(2);
    expect(played[1]?.[0].part).toBe(played[0]?.[0].part);
    expect(played[1]?.[1]?.part).not.toBe(played[0]?.[1]?.part);
    // The first is what the others take their notes from.
    state.select(0);
    turn(0.1);
    expect(asked).toHaveLength(5);
  });

  it("are made louder and softer without asking for anything", () => {
    const { state, asked, played } = playing();
    state.mute(1, true);
    TestBed.tick();
    expect(asked).toHaveLength(2);
    expect(played.at(-1)?.[1]?.gain).toBe(0);
    // The other no louder for it.
    expect(played.at(-1)?.[0].gain).toBe(played[0]?.[0].gain);
  });

  it("joins as its role says, and is shaped next", () => {
    const { state } = playing();
    state.join(take, BELLS, { at: 0.4, returns: "together" });
    expect(state.selected()).toBe(2);
    expect(state.value(SPACE)).toBe(0.8);
    const as = { take: "c", at: 0.4, returns: "together", mapping: ["notes"], trim: take.voice };
    expect(state.settings().over[1]).toMatchObject(as);
    state.undo();
    expect(state.settings().over).toHaveLength(1);
    expect(state.selected()).toBe(1);
  });

  it("plays as much of its take as it is told to, and can be told otherwise", () => {
    const { state } = playing();
    const trims = (): unknown[] => [state.settings().trim, state.settings().over[0]?.trim];
    state.trim(1, { fromS: 2, toS: 5 });
    state.trim(0, { fromS: 1, toS: 9 });
    expect(trims()).toEqual([{ fromS: 1, toS: 9 }, { fromS: 2, toS: 5 }]);
    // A mood is how it is played, and not what.
    state.select(1);
    state.pickUp(state.read(BELLS.settings));
    expect(trims()).toEqual([{ fromS: 1, toS: 9 }, { fromS: 2, toS: 5 }]);
    state.trim(0, null);
    expect(trims()[0]).toBeNull();
    state.undo();
    state.undo();
    state.undo();
    expect(trims()).toEqual([null, { fromS: 2, toS: 5 }]);
  });

  it("keeps the beat there is, when it joins in", () => {
    const { state } = playing();
    expect(state.settings().over[0]?.knobs).not.toHaveProperty("beat");
    state.settings.update((settings) => ({ ...settings, knobs: { ...settings.knobs, beat: 1 } }));
    state.join(take, BELLS, { at: 0, returns: "freely" });
    expect(state.settings().over[1]?.knobs).toEqual({ space: 0.8, beat: 1 });
  });

  it("makes the piece long enough for what joins it", () => {
    const { state, answer } = setUp();
    state.open("a", "mapping=field", null);
    TestBed.tick();
    answer(0);
    // Thirty seconds over rounds of twenty.
    state.join(take, BELLS, { at: 0, returns: "together" });
    expect(state.settings().rounds).toBe(2);
    // Two minutes at least, for one that drifts.
    state.join(take, BELLS, { at: 0, returns: "freely" });
    expect(state.settings().rounds).toBe(6);
  });

  it("does not forget the ones in use, however long a hand turns something else", () => {
    const { state, asked, played, answer, turn } = playing();
    state.select(1);
    for (let i = 2; i < 60; i++) {
      turn(Math.round(i) / 100);
      answer(asked.length - 1);
    }
    expect(played.at(-1)?.[0].part).toBe(played[0]?.[0].part);
    expect(asked.filter(({ query }) => query === FIRST)).toHaveLength(1);
  });

  it("goes on without a part whose recording is gone, and says so", () => {
    const { state, played, answer, refuse, feedback } = setUp();
    state.open("a", LAYERED, null);
    TestBed.tick();
    answer(0);
    refuse(1, "not_found");
    expect(state.query()).toBe("mapping=field");
    expect(state.changed()).toBe(false);
    expect(feedback.tell).toHaveBeenCalledOnce();
    // By itself it does not come round six times, which is another thing to ask for.
    answer(2);
    expect(played.at(-1)).toHaveLength(1);
  });

  it("does not take any other trouble for that", () => {
    const { state, answer, refuse } = setUp();
    state.open("a", LAYERED, null);
    TestBed.tick();
    answer(0);
    refuse(1, "storage_io");
    expect(state.settings().over).toHaveLength(1);
    expect(state.trouble()?.message).toBe("storage_io");
  });

  it("takes back one tap at a time, however quickly they came", () => {
    const { state } = playing();
    state.mute(1, true);
    state.returns(1, "freely");
    state.leave(1);
    state.undo();
    expect(state.settings().over[0]).toMatchObject({ muted: true, returns: "freely" });
    state.undo();
    expect(state.settings().over[0]).toMatchObject({ muted: true, returns: "together" });
    state.undo();
    expect(state.settings().over[0]).toMatchObject({ muted: false, returns: "together" });
  });

  it("leaves the first alone, and by itself again", () => {
    const { state } = playing();
    state.select(1);
    state.leave(1);
    expect(state.query()).toBe("mapping=field");
    expect(state.selected()).toBe(0);
  });

  it("takes a mood for the one being shaped, and a kept version for all", () => {
    const { state } = playing();
    state.select(1);
    state.pickUp(state.read("mapping=tonnetz&space=1"));
    expect(state.settings()).toMatchObject({ mapping: ["field"], rounds: 6 });
    expect(state.settings().over[0]).toMatchObject({ take: "b", level: 0.7, mapping: ["tonnetz"] });
    state.restore(state.read("mapping=field&space=0"));
    expect(state.settings().over).toHaveLength(0);
  });
});

describe("the map", () => {
  /** Where the part being shaped is. */
  const at = (state: StudioState): number[] => (state.places()[state.selected()] ?? []).map((x) => Math.round(x * 100) / 100);

  it("has a slider and a finger move each other", () => {
    const { state, turn } = setUp();
    state.open("a", "mapping=field&space=0.5", null);
    expect(at(state)).toEqual([0.5, 0.5]);
    turn(0.2);
    expect(at(state)).toEqual([0.5, 0.8]);
    state.wander(0, [0.75, 0.3]);
    expect([state.value(SPACE), state.value(TONE)]).toEqual([0.7, 0.5]);
    expect(at(state)).toEqual([0.75, 0.3]);
  });

  it("keeps a finger where it is between two steps of a slider", () => {
    const { state } = setUp();
    state.open("a", "mapping=field", null);
    state.wander(0, [0.612, 0.487]);
    expect(state.places()[0]).toEqual([0.612, 0.487]);
    state.undo();
    expect(at(state)).toEqual([0.5, 0.65]);
  });

  describe("a path", () => {
    it("is where the finger was and when, made of what there was before, and one step to take back", async () => {
      const { state, go, player } = setUp();
      state.open("a", "mapping=field&space=0.5", null);
      await state.draw();
      expect(state.draws()).toBe(0);
      go(0.25);
      state.wander(0, [0.75, 0.25]);
      go(0.5);
      state.wander(0, [1, 1]);
      go(0.9);
      state.finish();

      const path = [
        { when: 0, place: [0.5, 0.5] },
        // It waited until the finger came, and where the finger had been until it went on.
        { when: 0.25, place: [0.5, 0.5] },
        { when: 0.25, place: [0.75, 0.25] },
        { when: 0.5, place: [0.75, 0.25] },
        { when: 0.5, place: [1, 1] },
      ];
      expect(state.settings()).toMatchObject({ knobs: { space: 0.5 }, rounds: 1, path });
      expect(player.seek).toHaveBeenLastCalledWith(0);
      // The sliders show where it is just then, and are nobody's to turn.
      go(0.3);
      expect(at(state)).toEqual([0.75, 0.25]);
      expect(state.value(TONE)).toBe(0.5);
      expect(state.goes(TONE)).toBe(true);
      state.undo();
      expect(state.query()).toBe("mapping=field&space=0.5");
      expect(state.canUndo()).toBe(false);
    });

    it("lasts as long as somebody draws, where nothing says how long that is", async () => {
      const { state, go } = setUp();
      state.open("a", "mapping=field", null);
      await state.draw();
      for (const rounds of [0.5, 0.95, 0.2, 0.9, 0.3]) go(rounds);
      state.wander(0, [1, 1]);
      state.finish();
      expect(state.settings().rounds).toBe(3);
      expect(state.settings().path?.at(-1)?.when).toBeCloseTo(2.3 / 3);
    });

    it("ends with a piece that has a length", async () => {
      const { state, go } = setUp();
      state.open("a", "mapping=field&rounds=4", null);
      await state.draw();
      go(1);
      state.wander(0, [1, 1]);
      go(3.9);
      go(0.05);
      expect(state.draws()).toBeNull();
      expect(state.settings().rounds).toBe(4);
      expect(state.settings().path?.at(-1)?.when).toBeCloseTo(0.25);
    });

    it("ends with the music, and is none where the finger stood still", async () => {
      const { state, go, player } = setUp();
      state.open("a", "mapping=field", null);
      await state.draw();
      TestBed.tick();
      go(0.4);
      player.playing.set(false);
      TestBed.tick();
      expect([state.draws(), state.settings().path, state.canUndo()]).toEqual([null, null, false]);
    });

    it("can take all of the piece, however quickly it was drawn", () => {
      const { state } = setUp();
      state.open("a", "mapping=field&path=0.500.500_100.800.500_200.100.0", null);
      expect(state.early()).toBeCloseTo(0.2);
      state.spread();
      expect(state.settings().path?.map(({ when }) => when)).toEqual([0, 0.5, 1]);
      expect(state.early()).toBeNull();
      state.undo();
      expect(state.early()).toBeCloseTo(0.2);
    });

    it("gives way to a finger, a mood and staying, which are another sound", () => {
      const drawn = "mapping=field&path=0.500.500_1000.1000.0";
      for (const change of ["wander", "pickUp", "stay"] as const) {
        const { state, go } = setUp();
        state.open("a", `${drawn}&rounds=2`, null);
        go(1);
        if (change === "wander") state.wander(0, [0.2, 0.2]);
        if (change === "pickUp") state.pickUp({ mapping: ["notes"], knobs: {} });
        if (change === "stay") state.stay();
        expect(state.settings().path).toBeNull();
        // Halfway along it.
        if (change === "stay") expect(at(state)).toEqual([0.75, 0.25]);
        if (change === "stay") expect(state.settings().rounds).toBe(1);
        state.undo();
        expect(state.settings().path).not.toBeNull();
        TestBed.resetTestingModule();
      }
    });
  });

  it("does not throw away at the first touch what was set by hand", () => {
    // Nowhere near a mood, and in a manner none of them has.
    const { state, turn } = setUp();
    state.open("a", "mapping=field&tone=-0.8", null);
    turn(0.05);
    const [place = [NaN, NaN]] = state.places();
    state.wander(0, [place[0] + 0.001, place[1]]);
    expect([state.value(SPACE), state.value(TONE)]).toEqual([0.05, -0.8]);
    // Nor on the way back from somewhere else.
    state.wander(0, [0.9, 0.2]);
    state.wander(0, place);
    expect([state.value(SPACE), state.value(TONE)]).toEqual([0.05, -0.8]);
  });

  it("moves the part whose dot is under the finger, and shapes that one from then on", () => {
    const { state } = setUp();
    const second = encodeURIComponent("take=b&mapping=notes&height=1");
    state.open("a", `mapping=field&part=${second}`, null);
    state.wander(1, [0.2, 0.2]);
    expect(state.selected()).toBe(1);
    expect(state.settings().knobs).toEqual({});
    expect(state.settings().over[0]?.knobs).toEqual({ space: 0.8, tone: -0.6 });
  });

  it("is one step to take back, however far a finger went", () => {
    const { state } = setUp();
    state.open("a", "mapping=field", null);
    for (let i = 1; i < 9; i++) state.wander(0, [i / 10, i / 10]);
    state.undo();
    expect(state.query()).toBe("mapping=field");
  });
});

describe("when there is no piece", () => {
  it("says why, and knows the one trouble somebody can do something about", () => {
    const { state, api } = setUp();
    api.part.mockImplementation(() => {
      const why = { kind: "rejected", code: "no_calibration", message: "record the vowels" } as const;
      return throwError(() => new ApiError(why)) as unknown as Subject<Part>;
    });
    state.open("a", "mapping=field", null);
    TestBed.tick();
    expect(state.trouble()).toEqual({ message: "record the vowels", needsVoice: true });
  });
});
