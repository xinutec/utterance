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
import type { Knob, MappingChoice, Noticed, Piece } from "../../models";
import { ApiError, RecordingsApi } from "../../recordings-api";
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
  primary: true,
};
const MAPPINGS: MappingChoice[] = [
  { name: "field", label: "Flow", makes: "texture", about: "" },
  { name: "tonnetz", label: "Chords", makes: "texture", about: "" },
];
const MOODS = [
  { name: "Choir", about: "", settings: "mapping=tonnetz&space=0.5" },
  { name: "Drone", about: "", settings: "mapping=field&space=1" },
];

/** A piece that knows what it was asked for, which is all that matters here. */
const pieceOf = (query: string): Piece => ({ query }) as unknown as Piece;

function setUp() {
  /** Every request for a piece, answered when the test says so. */
  const asked: { query: string; answer: Subject<Piece> }[] = [];
  const api = {
    piece: vi.fn((_: string, query: string) => {
      const answer = new Subject<Piece>();
      asked.push({ query, answer });
      return answer;
    }),
    difference: vi.fn(() => of<Noticed>({ verdict: "clear", words: ["brighter"] })),
    kept: vi.fn(() => of([])),
    keep: vi.fn((_: string, name: string, settings: string) => of([{ name, settings, keptAtMs: 1 }])),
  };
  const played: Piece[] = [];
  const player = {
    load: vi.fn((piece: Piece) => played.push(piece)),
    now: () => 0,
    durationS: signal(10),
  };
  const controls = { knobs: signal([SPACE]), mappings: signal(MAPPINGS), moods: signal(MOODS) };
  TestBed.configureTestingModule({
    providers: [
      StudioState,
      { provide: RecordingsApi, useValue: api },
      { provide: Player, useValue: player },
      { provide: ControlsStore, useValue: controls },
    ],
  });
  const state = TestBed.inject(StudioState);
  const answer = (index: number): void => {
    const request = asked[index];
    request?.answer.next(pieceOf(request.query));
    request?.answer.complete();
    TestBed.tick();
  };
  const turn = (value: number): void => {
    state.turn(SPACE, value);
    TestBed.tick();
  };
  const heard = (): unknown => (played.at(-1) as unknown as { query: string } | undefined)?.query;
  return { state, api, asked, played, answer, turn, heard };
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
    state.pickUp("mapping=tonnetz");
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

describe("when there is no piece", () => {
  it("says why, and knows the one trouble somebody can do something about", () => {
    const { state, api } = setUp();
    api.piece.mockImplementation(() => {
      const why = { kind: "rejected", code: "no_calibration", message: "record the vowels" } as const;
      return throwError(() => new ApiError(why)) as unknown as Subject<Piece>;
    });
    state.open("a", "mapping=field", null);
    TestBed.tick();
    expect(state.trouble()).toEqual({ message: "record the vowels", needsVoice: true });
  });
});
