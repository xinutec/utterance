import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  type ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  input,
  untracked,
  viewChild,
} from "@angular/core";

import { type Music, durationOf } from "../../audio/music";
import { Player } from "../../audio/player";
import type { Part } from "../../models";
import { Clock } from "../../shared/clock.pipe";
import { type Look, PartLook } from "./look";
import {
  PIXELS_PER_SECOND,
  Picture,
  type View,
  drawBars,
  beatsAbout,
  drawBeats,
  drawGlow,
  drawNight,
  drawPresent,
  drawVeil,
  inView,
} from "./stage-picture";

/** One picture giving way to the next, as one sound does. */
const DISSOLVE_MS = 220;

/** A finger that has moved this far is pulling the music along and not tapping it. */
const DRAG_PX = 6;

/** While pulled along, the music is let go of and caught again this often. */
const SCRUB_MS = 90;

/** Positions the overview can be set to: finer than any finger. */
const PLACES = 1000;

/** How plainly a part is drawn, from a muted one to the loudest there is. */
const MUTED = 0.12;
const SOFTEST = 0.4;

/** A piece as it is shown. */
interface Scene {
  readonly parts: readonly { readonly look: PartLook; readonly presence: number }[];
  readonly durationS: number;
  readonly roundS: number;
  readonly low: number;
  readonly high: number;
}

/** Once through a part, somewhere in view. */
interface InView {
  readonly look: Look;
  /** Seconds into it. */
  readonly at: number;
  readonly presence: number;
}

/**
 * The piece as it goes by: every voice a ribbon, each part in colours of its own, with
 * the present a third of the way in. Tap to play and stop, pull to move through it.
 */
@Component({
  selector: "app-stage",
  templateUrl: "./stage.html",
  styleUrl: "./stage.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Clock],
})
export class Stage {
  readonly player = inject(Player);
  readonly music = input.required<Music | null>();

  readonly places = PLACES;
  readonly place = computed(() =>
    Math.round((PLACES * this.player.at()) / (this.player.durationS() || 1)),
  );

  /** Parts as they look, for as long as somebody has them. */
  private readonly looks = new WeakMap<Part, PartLook>();
  private readonly scene = computed<Scene | null>(() => {
    const music = this.music();
    if (!music) return null;
    const loudest = Math.max(...music.map(({ gain }) => gain)) || 1;
    const parts = music.map(({ part, gain }, i) => ({
      look: this.looked(part, i),
      presence: gain > 0 ? SOFTEST + (1 - SOFTEST) * (gain / loudest) : MUTED,
    }));
    return {
      parts,
      durationS: durationOf(music),
      roundS: music[0].part.roundS,
      low: Math.min(...parts.map(({ look }) => look.low)),
      high: Math.max(...parts.map(({ look }) => look.high)),
    };
  });
  /** A piece in which nothing sings or rings: a night with no reason given looks broken. */
  readonly silent = computed(() => {
    const parts = this.scene()?.parts;
    return parts?.every(({ look }) => {
      const first = look.round(0);
      return !first || (first.ribbons.length === 0 && first.strikes.length === 0);
    });
  });
  readonly lanes = computed(() => this.scene()?.parts.length ?? 1);

  private readonly picture = viewChild.required<ElementRef<HTMLCanvasElement>>("picture");
  private readonly overview = viewChild.required<ElementRef<HTMLCanvasElement>>("overview");

  private frame = 0;
  private lively = true;
  /** What is on show, what it is giving way to, and since when. */
  private shown: Scene | null = null;
  private leaving: Scene | null = null;
  private changedAt = 0;
  /** What is in view of them, as drawn, and the whole piece in a row, unheard and heard. */
  private pictures: Picture[] = [];
  private rows: { scene: Scene; width: number; unheard: HTMLCanvasElement; heard: HTMLCanvasElement } | null = null;
  /** The pitches in view, which move to a new piece's and do not jump. */
  private view: View = { low: 7, high: 9 };
  private pull: { x: number; at: number; moved: boolean; sent: number } | null = null;

  constructor() {
    const destroy = inject(DestroyRef);
    afterNextRender(() => {
      const calm = window.matchMedia("(prefers-reduced-motion: reduce)");
      this.lively = !calm.matches;
      const observer = new ResizeObserver(() => {
        this.wake();
      });
      observer.observe(this.picture().nativeElement);
      destroy.onDestroy(() => {
        observer.disconnect();
        cancelAnimationFrame(this.frame);
      });
    });
    effect(() => {
      const next = this.scene();
      this.player.playing();
      this.player.at();
      untracked(() => {
        if (next !== this.shown) {
          this.leaving = this.shown;
          if (!this.shown && next) this.view = { low: next.low, high: next.high };
          this.shown = next;
          this.changedAt = performance.now();
        }
        this.wake();
      });
    });
  }

  took(event: PointerEvent): void {
    if (event.button !== 0 || !this.shown) return;
    this.pull = { x: event.clientX, at: this.player.now(), moved: false, sent: 0 };
    this.picture().nativeElement.setPointerCapture(event.pointerId);
  }

  pulled(event: PointerEvent): void {
    const { pull } = this;
    if (!pull) return;
    const by = event.clientX - pull.x;
    if (Math.abs(by) > DRAG_PX) pull.moved = true;
    const now = performance.now();
    if (!pull.moved || now - pull.sent < SCRUB_MS) return;
    pull.sent = now;
    this.go(pull.at - by / PIXELS_PER_SECOND);
  }

  letGo(event: PointerEvent): void {
    const { pull } = this;
    this.pull = null;
    if (!pull) return;
    if (pull.moved) this.go(pull.at - (event.clientX - pull.x) / PIXELS_PER_SECOND);
    else this.player.toggle();
  }

  /** The browser took the gesture over: to scroll the page, say. */
  lost(): void {
    this.pull = null;
  }

  seek(event: Event): void {
    if (event.target instanceof HTMLInputElement) {
      this.player.seek(event.target.valueAsNumber / PLACES);
    }
  }

  private go(at: number): void {
    this.player.seek(at / (this.player.durationS() || 1));
  }

  /** Draw at the next frame, and go on for as long as anything moves. */
  private wake(): void {
    if (this.frame === 0) {
      this.frame = requestAnimationFrame(() => {
        this.frame = 0;
        if (this.draw()) this.wake();
      });
    }
  }

  /** Draw this instant; says whether the next will differ. */
  private draw(): boolean {
    const playing = this.player.playing();
    const now = this.player.now();
    const arrived = this.lively ? Math.min(1, (performance.now() - this.changedAt) / DISSOLVE_MS) : 1;
    if (arrived === 1) this.leaving = null;
    const settled = this.follow();

    const stage = surface(this.picture().nativeElement);
    if (stage) {
      const { ctx, width, height } = stage;
      const range = this.shown ?? this.view;
      const on = this.inView(now, arrived, width).map((one) => ({
        ...one,
        picture: this.of(one.look, range, stage),
      }));
      this.pictures = on.map(({ picture }) => picture);
      drawNight(ctx, width, height);
      const [first] = this.shown?.parts ?? [];
      const starts = (startS: number): number[] => this.times(startS, this.shown?.durationS ?? 0);
      if (first) drawBeats(ctx, width, height, beatsAbout(first.look.part, starts, now, inView(width)));
      for (const { picture, at, presence } of on) picture.lay(ctx, this.view, at, presence);
      drawVeil(ctx, width, height);
      for (const { look, at, presence } of on) {
        if (at >= 0 && at < look.durationS) drawGlow(ctx, width, height, look, at, playing ? presence : 0.3);
      }
      for (const { picture, at, presence } of on) {
        picture.light(ctx, this.view, at, { sounding: playing, lively: this.lively, presence });
      }
      drawPresent(ctx, width, height);
    }
    this.drawOverview(now / (this.player.durationS() || 1));
    return playing || arrived < 1 || !settled;
  }

  /** Every round of every part that is in view at a moment, with what is still on its way out. */
  private inView(now: number, arrived: number, width: number): InView[] {
    const { shown, leaving } = this;
    const { before, after } = inView(width);
    const rounds = ({ parts, durationS }: Scene, at: number, share: (look: PartLook) => number): InView[] =>
      parts.flatMap(({ look, presence }) =>
        look.part.plays.rounds.flatMap(({ startS, plays }) => {
          return this.times(startS, durationS).flatMap((starts) => {
            const within = at - starts;
            const lasts = Math.max(look.part.roundS, look.part.plays.arrangements[plays]?.durationS ?? 0);
            if (within < -after || within > lasts + before) return [];
            const round = look.round(plays);
            const there = presence * share(look);
            return round && there > 0 ? [{ look: round, at: within, presence: there }] : [];
          });
        }),
      );
    if (!shown) return [];
    const [came, went] = [leaving, shown].map((scene) => new Set(scene?.parts.map(({ look }) => look)));
    return [
      // At another pace the same place in the music is another second.
      ...(leaving
        ? rounds(leaving, (now * leaving.roundS) / shown.roundS, (look) => (went?.has(look) ? 0 : 1 - arrived))
        : []),
      ...rounds(shown, now, (look) => (!leaving || came?.has(look) ? 1 : arrived)),
    ];
  }

  /** When something in the piece comes: what comes round is on its way again before the end, and still in sight after it. */
  private times(startS: number, durationS: number): number[] {
    return [
      startS,
      ...(this.player.loops() ? [startS + durationS] : []),
      ...(this.player.again ? [startS - durationS] : []),
    ];
  }

  /** A part as it looks, by its place among the others. */
  private looked(part: Part, place: number): PartLook {
    const held = this.looks.get(part);
    if (held?.place === place) return held;
    const look = new PartLook(part, place);
    this.looks.set(part, look);
    return look;
  }

  /** The picture of a round, drawn already or begun. */
  private of(look: Look, range: Readonly<View>, { width, height, density }: Surface): Picture {
    const held = this.pictures.find((p) => p.shows(look, range, width, height, density));
    return held ?? new Picture(look, range, width, height, density);
  }

  /** The whole piece in a row for every part, what has been heard of it bright. */
  private drawOverview(share: number): void {
    const row = surface(this.overview().nativeElement);
    const { shown } = this;
    if (!row) return;
    const { ctx, width, height, density } = row;
    ctx.clearRect(0, 0, width, height);
    if (!shown) return;
    if (this.rows?.scene !== shown || this.rows.width !== width || this.rows.unheard.height !== Math.round(height * density)) {
      const draw = (lit: boolean): HTMLCanvasElement => {
        const canvas = document.createElement("canvas");
        canvas.width = Math.round(width * density);
        canvas.height = Math.round(height * density);
        const on = canvas.getContext("2d");
        on?.setTransform(density, 0, 0, density, 0, 0);
        const each = height / shown.parts.length;
        shown.parts.forEach(({ look, presence }, i) => {
          if (!on) return;
          on.globalAlpha = presence;
          drawBars(on, { width, top: i * each + 1, height: each - 2 }, look.bars, look.palette, lit);
        });
        return canvas;
      };
      this.rows = { scene: shown, width, unheard: draw(false), heard: draw(true) };
    }
    const { unheard, heard } = this.rows;
    const x = share * width;
    ctx.drawImage(unheard, 0, 0, width, height);
    if (x > 0.5) {
      const across = Math.max(1, Math.round(x * density));
      ctx.clearRect(0, 0, x, height);
      ctx.drawImage(heard, 0, 0, across, heard.height, 0, 0, across / density, height);
    }
    ctx.fillStyle = "rgb(255 255 255 / 0.9)";
    ctx.fillRect(Math.min(width - 1.5, x), 0, 1.5, height);
  }

  /** Move the pitches in view toward the piece's; says whether they are there. */
  private follow(): boolean {
    const { shown, view } = this;
    if (!shown) return true;
    const near = Math.abs(shown.low - view.low) + Math.abs(shown.high - view.high) < 0.01;
    const by = near || !this.lively ? 1 : 0.14;
    view.low += (shown.low - view.low) * by;
    view.high += (shown.high - view.high) * by;
    return by === 1;
  }
}

/** A canvas ready to draw on, in CSS pixels. */
interface Surface {
  readonly ctx: CanvasRenderingContext2D;
  readonly width: number;
  readonly height: number;
  readonly density: number;
}

/** `canvas` as a {@link Surface}, or nothing while it has no size. */
function surface(canvas: HTMLCanvasElement): Surface | null {
  const ctx = canvas.getContext("2d");
  const { clientWidth: width, clientHeight: height } = canvas;
  if (!ctx || width === 0 || height === 0) return null;
  // Sharp on a phone, and no sharper than anybody sees: a third the pixels to fill.
  const density = Math.min(2, window.devicePixelRatio || 1);
  const [across, down] = [Math.round(width * density), Math.round(height * density)];
  if (canvas.width !== across || canvas.height !== down) {
    canvas.width = across;
    canvas.height = down;
  }
  ctx.setTransform(density, 0, 0, density, 0, 0);
  return { ctx, width, height, density };
}
