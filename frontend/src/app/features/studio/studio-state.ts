import { DestroyRef, Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { takeUntilDestroyed, toObservable } from "@angular/core/rxjs-interop";
import { EMPTY, catchError, debounceTime, forkJoin, map, of, switchMap } from "rxjs";

import type { Music } from "../../audio/music";
import { Player } from "../../audio/player";
import { ControlsStore } from "../../controls-store";
import type { Kept, Knob, Mapping, MoodChoice, Noticed, Part, RecordingMeta, Returns } from "../../models";
import { ApiError, RecordingsApi } from "../../recordings-api";
import { explain } from "../../recordings-store";
import { Feedback } from "../../shared/feedback";
import {
  INITIAL_SETTINGS,
  type Joined,
  MOST_PARTS,
  type Manner,
  type PartSettings,
  type Settings,
  audible,
  gains,
  knobValue,
  mostRounds,
  onlyPart,
  parseSettings,
  parts,
  settingsQuery,
  surprise,
  withJoined,
  withKnob,
  withMappings,
  withPart,
} from "./settings";
import { type Place, SoundMap, within } from "./sound-map";

/** Parts held on to, so that before and now, and undo, answer at once. */
const REMEMBERED = 32;

/** How long a piece is made at least, by coming round, for a part that returns freely: shorter, it would not get far. */
const LONG_S = 120;

/** How loud a part joins in, against the ones there are: under them, until somebody turns it up. */
const JOINS_AT = 0.7;

/** A hand that has been still this long has finished moving something. */
const SETTLED_MS = 700;

/** Steps that can be taken back. */
const HISTORY = 50;

/** What to ask for, to hear some settings: one query for every part. */
interface Wish {
  readonly id: string;
  readonly settings: Settings;
  readonly queries: readonly string[];
}

/** A mood where it lies on the map. */
export interface Mood {
  readonly name: string;
  readonly about: string;
  readonly manner: Manner;
  /** As written, which says whether it is what plays. */
  readonly query: string;
  readonly at: Place;
}

/** Where a finger on the map left a part, and what it was before the finger came. */
interface Left {
  readonly which: number;
  readonly manner: string;
  readonly at: Place;
  readonly own: Manner;
}

/** What a step taken back returns to: how it was, and what that was compared with. */
interface Step {
  readonly settings: Settings;
  readonly before: Settings;
}

/** Why there is no piece. */
export interface Trouble {
  readonly message: string;
  /** Nobody has recorded the vowels yet, which is the one thing to do about it. */
  readonly needsVoice: boolean;
}

/**
 * One take in the studio: what has been chosen for it, the piece that makes, and
 * what it is being compared with. Provided by the page, and gone with it.
 */
@Injectable()
export class StudioState {
  private readonly api = inject(RecordingsApi);
  private readonly controls = inject(ControlsStore);
  private readonly feedback = inject(Feedback);
  private readonly player = inject(Player);

  readonly id = signal<string | null>(null);
  readonly settings = signal<Settings>(INITIAL_SETTINGS);

  /** What the settings are compared with: where they were last picked up whole. */
  readonly before = signal<Settings>(INITIAL_SETTINGS);
  readonly hearingBefore = signal(false);
  /** Whether there is anything to tell apart. */
  readonly changed = computed(() => this.write(this.settings()) !== this.write(this.before()));

  /** The part being shaped; 0 is the first, which is the take itself. */
  private readonly chosen = signal(0);
  readonly selected = computed(() => Math.min(this.chosen(), this.settings().over.length));
  readonly part = computed<PartSettings>(() => parts(this.settings())[this.selected()] ?? this.settings());
  /** Whether there are as many parts as there can be. */
  readonly full = computed(() => parts(this.settings()).length >= MOST_PARTS);

  private readonly map = computed(() => {
    const [knobs, mappings, map] = [this.controls.knobs(), this.controls.mappings(), this.controls.map()];
    if (!map) return null;
    return new SoundMap({ knobs, mappings, map }, this.controls.moods().map((mood) => this.read(mood.settings)));
  });
  /** The moods, and where each of them lies. */
  readonly moods = computed<readonly Mood[]>(() =>
    this.controls.moods().map(({ name, about, settings }) => {
      const manner = this.read(settings);
      return { name, about, manner, query: this.writeManner(manner), at: this.placeOf(manner) };
    }),
  );
  private readonly left = signal<Left | null>(null);
  /** Where each part lies on the map, once there is one. */
  readonly places = computed<readonly Place[]>(() => {
    if (!this.map()) return [];
    const left = this.left();
    return parts(this.settings()).map((part, which) => {
      // To where the finger was exactly, which is between two steps of every slider.
      if (left?.which === which && left.manner === this.writeManner(part)) return left.at;
      return this.placeOf(part);
    });
  });

  readonly music = signal<Music | null>(null);
  readonly trouble = signal<Trouble | null>(null);
  /** What a listener would notice between before and now. */
  readonly noticed = signal<Noticed | null>(null);
  readonly kept = signal<readonly Kept[]>([]);

  readonly knobs = computed(() => audible(this.part(), this.controls.knobs()));
  /** The settings as a query string: a link, a request, a name for the choice. */
  readonly query = computed(() => this.write(this.settings()));
  /** How the part being shaped is played, in the same way: what a mood is compared with. */
  readonly manner = computed(() => this.writeManner(this.part()));

  private readonly history = signal<readonly Step[]>([]);
  readonly canUndo = computed(() => this.history().length > 0);
  private lastMove = -Infinity;

  /** Parts by what was asked for, what should be playing, and whether anything is on its way. */
  private readonly remembered = new Map<string, Part>();
  private wanted: Wish | null = null;
  private asking = false;

  constructor() {
    // What is wanted: whenever it changes, by whichever hand.
    effect(() => {
      const id = this.id();
      const heard = this.hearingBefore() ? this.before() : this.settings();
      if (id === null || this.controls.knobs().length === 0) return;
      const queries = parts(heard).map((_, i) => this.write(onlyPart(heard, i)));
      untracked(() => {
        this.wanted = { id, settings: heard, queries };
        this.fulfil();
      });
    });

    // Said once the hand has stopped: the ear model takes longer than the hand.
    toObservable(
      computed(() => ({ id: this.id(), a: this.write(this.before()), b: this.query() })),
    )
      .pipe(
        debounceTime(SETTLED_MS),
        switchMap(({ id, a, b }) => {
          if (id === null || a === b) {
            this.noticed.set(null);
            return EMPTY;
          }
          const at = this.player.now() / (this.player.durationS() || 1);
          return this.api.difference(id, a, b, at).pipe(
            // Nothing depends on it: the music has changed whether or not it is said how.
            catchError(() => {
              this.noticed.set(null);
              return EMPTY;
            }),
          );
        }),
        takeUntilDestroyed(inject(DestroyRef)),
      )
      .subscribe((noticed) => {
        this.noticed.set(noticed);
      });
  }

  /** Open a take with these settings, or as this browser last left it. */
  open(id: string, query: string, before: string | null): void {
    const [mood] = this.controls.moods();
    // What the link says, else how it was left, else the mood everybody starts from.
    const start = this.read([query, remembered(id), mood?.settings].find((q) => q) ?? "");
    this.id.set(id);
    this.chosen.set(0);
    this.settings.set(start);
    this.before.set(before === null ? start : this.read(before));
    this.hearingBefore.set(false);
    this.history.set([]);
    this.noticed.set(null);
    this.kept.set([]);
    this.api.kept(id).subscribe({
      next: (kept) => {
        if (this.id() === id) this.kept.set(kept);
      },
      // dev-lint: allow-ignored-error the page works without them, and keeping one asks again
      error: () => {},
    });
  }

  read(query: string): Settings {
    return parseSettings(query, this.controls.knobs(), this.controls.mappings());
  }

  write(settings: Settings): string {
    return settingsQuery(settings, this.controls.knobs());
  }

  /** A mood, as the query string its settings would have. */
  writeManner({ mapping, knobs }: Manner): string {
    return this.write({ ...INITIAL_SETTINGS, mapping, knobs });
  }

  value(knob: Knob): number {
    return knobValue(this.part(), knob);
  }

  turn(knob: Knob, value: number): void {
    this.shape((part) => withKnob(part, knob, value));
  }

  play(mappings: readonly Mapping[]): void {
    this.shape((part) => withMappings(part, mappings, this.controls.mappings()));
  }

  /** Where a way of playing lies on the map, or as near as the map goes. */
  placeOf(manner: Manner): Place {
    return within(this.map()?.place(manner) ?? [0.5, 0.5]);
  }

  /** Whether it is bells and nothing else, which have a map of their own. */
  isBells(manner: Manner): boolean {
    return this.map()?.isBells(manner) ?? false;
  }

  /** What a part sounds like at a place, were it there. */
  soundAt(at: Place, manner: Manner): Manner {
    return this.map()?.sound(at, manner, null) ?? manner;
  }

  /** Have a part sound as it does at a place on the map, and shape it from here on. */
  wander(which: number, at: Place): void {
    const [map, part, left] = [this.map(), parts(this.settings())[which], this.left()];
    if (!map || !part) return;
    this.select(which);
    // Whatever the finger finds is a place of its own while it wanders, or its first touch
    // would throw away what was set by hand. What it left there itself is on the map already.
    const own = left?.which === which && left.manner === this.writeManner(part) ? left.own : part;
    const { knobs } = map.sound(at, part, own);
    this.move(withPart(this.settings(), which, (p) => ({ ...p, knobs })));
    this.left.set({ which, manner: this.writeManner({ ...part, knobs }), at, own });
  }

  /** Play the part being shaped in the manner of a mood. What is changed from here on is compared with it. */
  pickUp(mood: Manner): void {
    const { mapping, knobs } = mood;
    this.adopt(withPart(this.settings(), this.selected(), (part) => ({ ...part, mapping, knobs })));
  }

  /** Take up settings whole, every part of them. */
  restore(settings: Settings): void {
    // Which voice it is played in is kept unless it says.
    this.adopt({ ...settings, calibration: settings.calibration ?? this.settings().calibration });
  }

  surprise(): void {
    this.pickUp(surprise(this.controls.knobs(), this.controls.mappings(), Math.random));
  }

  select(which: number): void {
    this.chosen.set(which);
  }

  /**
   * Have another take play over the first, and shape it next: in a role, from `at` rounds
   * in, either with every round or in its own time.
   */
  join(take: RecordingMeta, role: MoodChoice, { at, returns }: { at: number; returns: Returns }): void {
    const settings = this.settings();
    const { mapping, knobs } = this.read(role.settings);
    const joined: Joined = { take: take.id, mapping, knobs, level: JOINS_AT, muted: false, at, returns };
    // For all of it to be heard, or for long enough to meet the first in many places.
    const roundS = this.music()?.[0].part.roundS ?? take.durationS;
    const least = Math.ceil((returns === "freely" ? LONG_S : take.durationS) / roundS);
    this.step({
      ...settings,
      rounds: Math.min(mostRounds(roundS), Math.max(settings.rounds, least)),
      over: [...settings.over, joined],
    });
    this.chosen.set(settings.over.length + 1);
  }

  /** Take a part out again. By itself the first has no need to come round. */
  leave(which: number): void {
    const settings = this.settings();
    const over = settings.over.filter((_, i) => i + 1 !== which);
    this.step({ ...settings, over, rounds: over.length > 0 ? settings.rounds : 1 });
    this.chosen.update((chosen) => (chosen >= which ? chosen - 1 : chosen));
  }

  mute(which: number, muted: boolean): void {
    this.step(withPart(this.settings(), which, (part) => ({ ...part, muted })));
  }

  balance(which: number, level: number): void {
    this.move(withPart(this.settings(), which, (part) => ({ ...part, level })));
  }

  /** How a part over the first comes back, and how many rounds in it comes first. */
  returns(which: number, returns: Returns): void {
    this.step(withJoined(this.settings(), which, { returns }));
  }

  start(which: number, at: number): void {
    this.move(withJoined(this.settings(), which, { at }));
  }

  /** How many rounds of the first part the piece lasts. */
  lastFor(rounds: number): void {
    this.move({ ...this.settings(), rounds });
  }

  undo(): void {
    const last = this.history().at(-1);
    if (!last) return;
    this.history.update((all) => all.slice(0, -1));
    this.lastMove = -Infinity;
    this.hearingBefore.set(false);
    this.settings.set(last.settings);
    this.before.set(last.before);
  }

  /** Keep the settings under a name; says what went wrong, or nothing. */
  keep(name: string, done: (trouble: string | null) => void): void {
    const id = this.id();
    if (id === null) return;
    this.api.keep(id, name, this.query()).subscribe({
      next: (kept) => {
        this.kept.set(kept);
        // From here on, compared with what was kept.
        this.before.set(this.settings());
        done(null);
      },
      error: (err: unknown) => {
        done(explain(err));
      },
    });
  }

  unkeep(kept: Kept, failed: (message: string) => void): void {
    const id = this.id();
    if (id === null) return;
    this.api.unkeep(id, kept.keptAtMs).subscribe({
      next: (left) => {
        this.kept.set(left);
      },
      error: (err: unknown) => {
        failed(explain(err));
      },
    });
  }

  private shape(change: <P extends PartSettings>(part: P) => P): void {
    this.move(withPart(this.settings(), this.selected(), change));
  }

  private adopt(settings: Settings): void {
    this.step(settings);
    this.before.set(settings);
  }

  /** Change the settings with one tap, which is a step to take back by itself. */
  private step(settings: Settings): void {
    this.lastMove = -Infinity;
    this.move(settings);
    this.lastMove = -Infinity;
  }

  /** Change the settings, as one step to take back however many events a drag is. */
  private move(settings: Settings): void {
    const was = this.settings();
    if (this.write(was) === this.write(settings)) return;
    const now = performance.now();
    if (now - this.lastMove > SETTLED_MS) {
      const step = { settings: was, before: this.before() };
      this.history.update((all) => [...all.slice(1 - HISTORY), step]);
    }
    this.lastMove = now;
    // Turning something while hearing before means: now, and like this.
    this.hearingBefore.set(false);
    this.settings.set(settings);
    const id = this.id();
    if (id !== null) remember(id, this.write(settings));
  }

  /**
   * Have what is wanted play. One request for all of it at a time, and when that is
   * answered the latest wish next: asking at every step of a slider and dropping the
   * answers would leave a moving hand hearing nothing change until it stopped.
   */
  private fulfil(): void {
    const { wanted } = this;
    if (!wanted || this.show(wanted) || this.asking) return;
    this.asking = true;
    const missing = new Set(wanted.queries.filter((query) => !this.remembered.has(key(wanted, query))));
    const each = [...missing].map((query) =>
      this.api.part(wanted.id, query).pipe(
        map((part) => ({ query, part, err: null })),
        catchError((err: unknown) => of({ query, part: null, err })),
      ),
    );
    forkJoin(each).subscribe((answers) => {
      this.asking = false;
      for (const { query, part } of answers) if (part) this.hold(key(wanted, query), part);
      // Overtaken, it still brings the sound nearer the hand; but not once what is
      // wanted is there already.
      if (this.wanted && this.show(this.wanted)) return;
      if (this.wanted?.id === wanted.id) this.show(wanted);
      const failed = answers.filter(({ part }) => part === null);
      if (this.wanted === wanted && failed.length > 0) this.manage(wanted, failed);
      else this.fulfil();
    });
  }

  /** Go on without the parts whose recordings are gone, or say what else is the matter. */
  private manage(wish: Wish, failed: readonly { readonly query: string; readonly err: unknown }[]): void {
    const gone = failed.map(({ query, err }) => {
      const take = wish.settings.over[wish.queries.indexOf(query) - 1]?.take;
      return err instanceof ApiError && err.code === "not_found" ? take : undefined;
    });
    const [other] = failed.filter((_, i) => gone[i] === undefined);
    if (other) {
      const { err } = other;
      const needsVoice = err instanceof ApiError && err.code === "no_calibration";
      this.trouble.set({ message: explain(err), needsVoice });
      return;
    }
    const without = (settings: Settings): Settings => {
      const over = settings.over.filter(({ take }) => !gone.includes(take));
      return { ...settings, over, rounds: over.length > 0 ? settings.rounds : 1 };
    };
    this.before.update(without);
    this.settings.update(without);
    this.feedback.tell("A part was left out: its recording is gone.");
  }

  /** Play what was wished for, if every part of it is here; says whether it was. */
  private show(wish: Wish): boolean {
    const loud = gains(wish.settings);
    const [first, ...others] = wish.queries.map((query, i) => {
      const part = this.remembered.get(key(wish, query));
      const take = wish.settings.over[i - 1]?.take ?? wish.id;
      return part && { part, take, gain: loud[i] ?? 0 };
    });
    const joined = others.filter((other) => other !== undefined);
    if (!first || joined.length < others.length) return false;
    this.trouble.set(null);
    const music: Music = [first, ...joined];
    // In use, however long ago it was asked for.
    music.forEach(({ part }, i) => {
      this.hold(key(wish, wish.queries[i] ?? ""), part);
    });
    const now = this.music();
    const same = now?.length === music.length && now.every((p, i) => p.part === music[i]?.part && p.gain === music[i].gain);
    if (!same) {
      this.music.set(music);
      this.player.load(music);
    }
    return true;
  }

  private hold(name: string, part: Part): void {
    // The newest again, if it was there.
    this.remembered.delete(name);
    this.remembered.set(name, part);
    const oldest = this.remembered.keys().next();
    if (this.remembered.size > REMEMBERED && !oldest.done) this.remembered.delete(oldest.value);
  }
}

const key = ({ id }: Wish, query: string): string => `${id}?${query}`;

/** Where a take was left, on this device: what is worth more is kept by name. */
const place = (id: string): string => `utterance.studio.${id}`;

function remembered(id: string): string | null {
  try {
    return localStorage.getItem(place(id));
  } catch {
    // Storage can be switched off; then a take opens where every take does.
    return null;
  }
}

function remember(id: string, query: string): void {
  try {
    localStorage.setItem(place(id), query);
  } catch {
    // As above.
  }
}
