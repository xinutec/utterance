import { DestroyRef, Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { takeUntilDestroyed, toObservable } from "@angular/core/rxjs-interop";
import { EMPTY, catchError, debounceTime, switchMap } from "rxjs";

import { Player } from "../../audio/player";
import { ControlsStore } from "../../controls-store";
import type { Kept, Knob, Mapping, Noticed, Piece } from "../../models";
import { ApiError, RecordingsApi } from "../../recordings-api";
import { explain } from "../../recordings-store";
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

/** Pieces held on to, so that before and now, and undo, answer at once. */
const REMEMBERED = 12;

/** A hand that has been still this long has finished moving something. */
const SETTLED_MS = 700;

/** Steps that can be taken back. */
const HISTORY = 50;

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
  private readonly player = inject(Player);

  readonly id = signal<string | null>(null);
  readonly settings = signal<Settings>(INITIAL_SETTINGS);

  /** What the settings are compared with: where they were last picked up whole. */
  readonly before = signal<Settings>(INITIAL_SETTINGS);
  readonly hearingBefore = signal(false);
  /** Whether there is anything to tell apart. */
  readonly changed = computed(() => this.write(this.settings()) !== this.write(this.before()));

  readonly piece = signal<Piece | null>(null);
  readonly trouble = signal<Trouble | null>(null);
  /** What a listener would notice between before and now. */
  readonly noticed = signal<Noticed | null>(null);
  readonly kept = signal<readonly Kept[]>([]);

  readonly knobs = computed(() => audible(this.settings(), this.controls.knobs()));
  /** The settings as a query string: a link, a request, a name for the choice. */
  readonly query = computed(() => this.write(this.settings()));

  private readonly history = signal<readonly Step[]>([]);
  readonly canUndo = computed(() => this.history().length > 0);
  private lastMove = -Infinity;

  /** Pieces by what was asked for, the one that should be playing, and whether one is on its way. */
  private readonly remembered = new Map<string, Piece>();
  private wanted = "";
  private asking = false;

  constructor() {
    // What is wanted: whenever it changes, by whichever hand.
    effect(() => {
      const id = this.id();
      const heard = this.hearingBefore() ? this.before() : this.settings();
      if (id === null || this.controls.knobs().length === 0) return;
      const query = this.write(heard);
      untracked(() => {
        this.want(id, query);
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

  value(knob: Knob): number {
    return knobValue(this.settings(), knob);
  }

  turn(knob: Knob, value: number): void {
    this.move(withKnob(this.settings(), knob, value));
  }

  play(mappings: readonly Mapping[]): void {
    this.move(withMappings(this.settings(), mappings, this.controls.mappings()));
  }

  /** Take up settings whole: a mood, or a kept version. What is changed from here on is compared with it. */
  pickUp(query: string): void {
    // Which voice it is played in is not part of a mood.
    const { calibration } = this.settings();
    const settings = this.read(query);
    this.adopt({ ...settings, calibration: settings.calibration ?? calibration });
  }

  surprise(): void {
    const { calibration } = this.settings();
    const somewhere = surprise(this.controls.knobs(), this.controls.mappings(), Math.random);
    this.adopt({ ...somewhere, calibration });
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

  private adopt(settings: Settings): void {
    this.lastMove = -Infinity;
    this.move(settings);
    this.lastMove = -Infinity;
    this.before.set(settings);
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
   * Have the piece for `query` play. One request at a time, and when it is answered
   * the latest wish next: asking at every step of a slider and dropping the answers
   * would leave a moving hand hearing nothing change until it stopped.
   */
  private want(id: string, query: string): void {
    const key = `${id}?${query}`;
    this.wanted = key;
    const held = this.remembered.get(key);
    if (held) this.show(id, held);
    else if (!this.asking) this.ask(id, query);
  }

  private ask(id: string, query: string): void {
    this.asking = true;
    const key = `${id}?${query}`;
    this.api.piece(id, query).subscribe({
      next: (piece) => {
        this.asking = false;
        this.hold(key, piece);
        // Overtaken, it still brings the sound nearer the hand; but not once what
        // is wanted is there already.
        const settled = this.wanted !== key && this.remembered.has(this.wanted);
        if (this.id() === id && !settled) this.show(id, piece);
        if (this.wanted !== key && !settled) this.askAgain();
      },
      error: (err: unknown) => {
        this.asking = false;
        if (this.wanted !== key) {
          this.askAgain();
          return;
        }
        this.trouble.set({
          message: explain(err),
          needsVoice: err instanceof ApiError && err.code === "no_calibration",
        });
      },
    });
  }

  private askAgain(): void {
    const id = this.id();
    if (id === null) return;
    const heard = this.hearingBefore() ? this.before() : this.settings();
    this.want(id, this.write(heard));
  }

  private show(id: string, piece: Piece): void {
    this.trouble.set(null);
    if (this.piece() === piece) return;
    this.piece.set(piece);
    this.player.load(piece, id);
  }

  private hold(key: string, piece: Piece): void {
    this.remembered.set(key, piece);
    const oldest = this.remembered.keys().next();
    if (this.remembered.size > REMEMBERED && !oldest.done) this.remembered.delete(oldest.value);
  }
}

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
