import {
  ChangeDetectionStrategy,
  Component,
  type ElementRef,
  booleanAttribute,
  computed,
  inject,
  input,
  signal,
  viewChild,
} from "@angular/core";

import { ControlsStore } from "../../controls-store";
import type { KnobName, Mapping } from "../../models";
import { RecordingsStore } from "../../recordings-store";
import { paintCanvas } from "../../shared/canvas";
import { type Side, sidesOf } from "./labels";
import { colourOf } from "./look";
import { type Manner, knobValue, parts } from "./settings";
import { type Place, apart, within } from "./sound-map";
import { StudioState } from "./studio-state";
import { type Feel, drawTerrain } from "./terrain";

/** The ground goes on this far beyond the map on every side, in pixels: half a dot lies there. */
const MARGIN_PX = 26;
/** And this far at the edges of a screen, where a finger that moves in from the side means back. */
const SCREEN_MARGIN_PX = 48;

/** How far a key moves a part, and with the shift key held, as a share of the way across. */
const NUDGE = 0.02;
const FAR = 0.1;
const KEYS: Readonly<Record<string, Place>> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowDown: [0, -1],
  ArrowUp: [0, 1],
};

/** Nearer than this, where a part was is under where it is. */
const MOVED = 0.04;

/** A place as percentages of the way across and up, for a style. */
interface Lies {
  readonly right: number;
  readonly up: number;
}
const lies = ([right, up]: Place): Lies => ({ right: 100 * right, up: 100 * up });

/**
 * All the ways it can sound, as a place to move about in: dark to bright from left to
 * right, still to lively from the bottom up, with the moods for landmarks. Every part is a
 * dot, to be pulled to where it should sound like.
 */
@Component({
  selector: "app-map-pad",
  templateUrl: "./map-pad.html",
  styleUrl: "./map-pad.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MapPad {
  readonly state = inject(StudioState);
  private readonly store = inject(RecordingsStore);
  private readonly table = inject(ControlsStore);

  /** Whether it has the screen to itself: then a finger anywhere on it moves the sound, and nothing scrolls. */
  readonly whole = input(false, { transform: booleanAttribute });

  private readonly ground = viewChild.required<ElementRef<HTMLCanvasElement>>("ground");

  readonly margin = computed(() => (this.whole() ? SCREEN_MARGIN_PX : MARGIN_PX));

  /** What the part being shaped is made of, and not how it is played: the ground is the same wherever it lies. */
  private readonly made = computed<readonly Mapping[]>(() => this.state.part().mapping, {
    equal: (a, b) => a.join() === b.join(),
  });

  /** The moods where they lie, those of the other map a little in the background. */
  readonly marks = computed(() => {
    const bells = this.state.isBells(this.state.part());
    const now = this.state.manner();
    return this.state.moods().map((mood) => ({
      ...mood,
      lies: lies(mood.at),
      here: mood.query === now,
      other: this.state.isBells(mood.manner) !== bells,
    }));
  });
  /** On which side of its place each name has room. */
  readonly sides = signal<readonly Side[]>([]);

  readonly dots = computed(() =>
    this.state.places().map((at, which) => {
      const take = this.state.settings().over[which - 1]?.take ?? this.state.id() ?? "";
      const { right, up } = lies(at);
      return {
        which,
        lies: { right, up },
        colour: colourOf(which),
        shaped: which === this.state.selected(),
        goes: this.state.settings().over[which - 1]?.path != null || (which === 0 && this.state.settings().path !== null),
        name: `${this.store.take(take)?.label ?? "A take"}: ${Math.round(right)}% bright, ${Math.round(up)}% lively`,
      };
    }),
  );

  /** The ways of the parts that have one. */
  readonly ways = computed(() =>
    this.state.paths().flatMap((path, which) =>
      path
        ? {
            which,
            shaped: which === this.state.selected(),
            colour: colourOf(which),
            points: path.map(({ place: [right, up] }) => `${100 * right},${100 * (1 - up)}`).join(" "),
          }
        : [],
    ),
  );

  /** Where the part being shaped was before, for as long as it is somewhere else. */
  readonly was = computed(() => {
    const which = this.state.selected();
    const before = parts(this.state.before())[which];
    const now = this.state.places()[which];
    if (!before || !now || this.ways().some((way) => way.which === which)) return null;
    const then = this.state.placeOf(before);
    if (apart(then, now) < MOVED) return null;
    return { from: lies(then), to: lies(now), colour: colourOf(which), query: this.state.writeManner(before) };
  });

  /** The dot under a finger, and how far from its middle the finger lies. One finger at a time: the first. */
  readonly held = signal<{ readonly finger: number; readonly which: number; readonly off: Place } | null>(null);

  constructor() {
    paintCanvas(this.ground, ({ ctx, width, height }) => {
      const [mapping, margin] = [this.made(), this.margin()];
      const [across, down] = [width - 2 * margin, height - 2 * margin];
      const made = {
        flow: mapping.includes("field"),
        chords: mapping.includes("tonnetz"),
        bells: mapping.includes("notes"),
      };
      drawTerrain(ctx, width, height, made, (right, up) => {
        const at: Place = [(right * width - margin) / across, (up * height - margin) / down];
        return this.feel(this.state.soundAt(at, { mapping, knobs: {} }));
      });
      const { font } = getComputedStyle(this.ground().nativeElement);
      this.sides.set(sidesOf(this.state.moods(), { width: across, height: down }, margin, font));
    });
  }

  /** On the ground: the part being shaped goes there. A mouse, or a finger that has the screen to itself, takes it along. */
  land(event: PointerEvent): void {
    if (event.button !== 0 || this.held() || (event.pointerType === "touch" && !this.whole())) return;
    this.ground().nativeElement.setPointerCapture(event.pointerId);
    this.held.set({ finger: event.pointerId, which: this.state.selected(), off: [0, 0] });
    this.pull(event);
  }

  /** The same for a finger that may be about to scroll the page: only once it was a tap. */
  tap(event: MouseEvent): void {
    this.state.wander(this.state.selected(), this.under(event));
  }

  take(event: PointerEvent, which: number): void {
    if (event.button !== 0 || this.held() || !(event.currentTarget instanceof HTMLElement)) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    const [at, under] = [this.state.places()[which] ?? [0.5, 0.5], this.under(event)];
    this.held.set({ finger: event.pointerId, which, off: [at[0] - under[0], at[1] - under[1]] });
    this.state.select(which);
  }

  pull(event: PointerEvent): void {
    const held = this.held();
    if (held?.finger !== event.pointerId) return;
    const [right, up] = this.under(event);
    this.state.wander(held.which, within([right + held.off[0], up + held.off[1]]));
  }

  letGo(event: PointerEvent): void {
    if (this.held()?.finger === event.pointerId) this.held.set(null);
  }

  /** The same from a keyboard. */
  nudge(event: KeyboardEvent, which: number): void {
    const [way, at] = [KEYS[event.key], this.state.places()[which]];
    if (!way || !at) return;
    event.preventDefault();
    const by = event.shiftKey ? FAR : NUDGE;
    this.state.wander(which, within([at[0] + by * way[0], at[1] + by * way[1]]));
  }

  /** The place on the map under a pointer, or the nearest there is. */
  private under(event: MouseEvent): Place {
    const { left, bottom, width, height } = this.ground().nativeElement.getBoundingClientRect();
    const margin = this.margin();
    return within([
      (event.clientX - left - margin) / (width - 2 * margin),
      (bottom - event.clientY - margin) / (height - 2 * margin),
    ]);
  }

  /** What a way of playing looks like, by the knobs that show. */
  private feel(manner: Manner): Feel {
    const share = (name: KnobName): number => {
      const knob = this.table.knobs().find((k) => k.name === name);
      if (!knob) return 0.5;
      return Math.min(1, Math.max(0, (knobValue(manner, knob) - knob.min) / (knob.max - knob.min)));
    };
    // Bells have no spread. What takes them up high is how far they follow the vowels.
    const high = this.state.isBells(manner) ? share("reach") : share("spread");
    return {
      bright: 0.05 + 0.45 * share("tone") + 0.5 * high,
      quick: share("pace") ** 0.6,
      restless: 1 - Math.sqrt(share("smooth")),
      many: share("voices"),
      long: share("ring"),
      far: share("space"),
    };
  }
}
