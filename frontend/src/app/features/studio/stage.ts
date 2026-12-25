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

import { Player } from "../../audio/player";
import type { Piece } from "../../models";
import { Clock } from "../../shared/clock.pipe";
import { type Look, look } from "./look";
import { PIXELS_PER_SECOND, Picture, drawBars, drawNight, drawVeil } from "./stage-picture";

/** One picture giving way to the next, as one sound does. */
const DISSOLVE_MS = 220;

/** A finger that has moved this far is pulling the music along and not tapping it. */
const DRAG_PX = 6;

/** While pulled along, the music is let go of and caught again this often. */
const SCRUB_MS = 90;

/** Positions the overview can be set to: finer than any finger. */
const PLACES = 1000;

/**
 * The piece as it goes by: every voice a ribbon, with the present a third of the way
 * in. Tap to play and stop, pull to move through it.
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
  readonly piece = input.required<Piece | null>();

  readonly places = PLACES;
  readonly place = computed(() =>
    Math.round((PLACES * this.player.at()) / (this.player.durationS() || 1)),
  );

  private readonly look = computed(() => {
    const piece = this.piece();
    return piece && look(piece);
  });
  /** A piece in which nothing sings or rings: a night with no reason given looks broken. */
  readonly silent = computed(() => {
    const look = this.look();
    return look !== null && look.ribbons.length === 0 && look.strikes.length === 0;
  });

  private readonly picture = viewChild.required<ElementRef<HTMLCanvasElement>>("picture");
  private readonly overview = viewChild.required<ElementRef<HTMLCanvasElement>>("overview");

  private frame = 0;
  private lively = true;
  /** What is on show, what it is giving way to, and since when. */
  private shown: Look | null = null;
  private leaving: Look | null = null;
  private changedAt = 0;
  /** The two of them as drawn, and the whole piece in a row, unheard and heard. */
  private pictures: Picture[] = [];
  private rows: { look: Look; width: number; unheard: HTMLCanvasElement; heard: HTMLCanvasElement } | null = null;
  /** The pitches in view, which move to a new piece's and do not jump. */
  private view = { low: 7, high: 9 };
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
      const next = this.look();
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
    const share = now / (this.player.durationS() || 1);
    const arrived = this.lively ? Math.min(1, (performance.now() - this.changedAt) / DISSOLVE_MS) : 1;
    if (arrived === 1) this.leaving = null;
    const settled = this.follow();

    const stage = surface(this.picture().nativeElement);
    if (stage) {
      const { ctx, width, height } = stage;
      const on = [
        { look: this.leaving, presence: 1 - arrived },
        { look: this.shown, presence: this.leaving ? arrived : 1 },
      ].flatMap(({ look, presence }) =>
        look && presence > 0
          ? // At another pace the same place in the music is another second.
            [{ picture: this.of(look, stage), at: share * look.durationS, presence }]
          : [],
      );
      drawNight(ctx, width, height);
      for (const { picture, at, presence } of on) picture.lay(ctx, this.view, at, presence);
      drawVeil(ctx, width, height);
      for (const { picture, at, presence } of on) {
        picture.light(ctx, this.view, at, { sounding: playing, lively: this.lively, presence });
      }
    }
    this.drawOverview(share);
    return playing || arrived < 1 || !settled;
  }

  /** The picture of a piece, drawn already or begun. */
  private of(look: Look, { width, height, density }: Surface): Picture {
    const held = this.pictures.find((p) => p.shows(look, width, height, density));
    if (held) return held;
    const picture = new Picture(look, width, height, density);
    this.pictures = [picture, ...this.pictures.filter((p) => p.look === this.shown || p.look === this.leaving)];
    return picture;
  }

  /** The whole piece in a row, what has been heard of it bright. */
  private drawOverview(share: number): void {
    const row = surface(this.overview().nativeElement);
    const { shown } = this;
    if (!row) return;
    const { ctx, width, height, density } = row;
    ctx.clearRect(0, 0, width, height);
    if (!shown) return;
    if (this.rows?.look !== shown || this.rows.width !== width) {
      const draw = (lit: boolean): HTMLCanvasElement => {
        const canvas = document.createElement("canvas");
        canvas.width = Math.round(width * density);
        canvas.height = Math.round(height * density);
        const on = canvas.getContext("2d");
        on?.setTransform(density, 0, 0, density, 0, 0);
        if (on) drawBars(on, width, height, shown, lit);
        return canvas;
      };
      this.rows = { look: shown, width, unheard: draw(false), heard: draw(true) };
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
