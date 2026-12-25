import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  type ElementRef,
  afterNextRender,
  effect,
  inject,
  input,
  viewChild,
} from "@angular/core";

import { Player } from "../../audio/player";
import type { Piece } from "../../models";
import { type ThemeColours, onColourSchemeChange, resolveThemeColours } from "../../shared/theme-colours";
import { tint } from "./look";

/** Notes on a piano within an octave. */
const PIANO = 12;

/** A voice quieter than this share of the loudest is not worth a light. */
const FAINT = 0.08;

/**
 * Notes round an octave, the tonic at the top: a tick for each of a piano's twelve, a
 * dot for each of the voice's own, and while a piece plays a light for every voice
 * where it is singing. Turning *Tuning* slides the dots between the two.
 */
@Component({
  selector: "app-wheel",
  templateUrl: "./wheel.html",
  styleUrl: "./wheel.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class Wheel {
  private readonly player = inject(Player);

  /** The notes, in cents above the tonic. */
  readonly scale = input.required<readonly number[]>();
  /** What may be playing in them. */
  readonly piece = input<Piece | null>(null);

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>("canvas");
  private frame = 0;
  /** Asked of the page once and not at every frame: the answer costs more than the drawing. */
  private theme: ThemeColours | null = null;
  /** Where the dots are, on their way to where they belong. */
  private dots: number[] = [];

  constructor() {
    const destroy = inject(DestroyRef);
    afterNextRender(() => {
      destroy.onDestroy(
        onColourSchemeChange(() => {
          this.theme = null;
          this.wake();
        }),
      );
    });
    destroy.onDestroy(() => {
      cancelAnimationFrame(this.frame);
    });
    effect(() => {
      this.scale();
      this.piece();
      this.player.playing();
      this.player.at();
      this.wake();
    });
  }

  private wake(): void {
    if (this.frame !== 0) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (this.draw()) this.wake();
    });
  }

  /** Draw this instant; says whether the next will differ. */
  private draw(): boolean {
    const canvas = this.canvas().nativeElement;
    const ctx = canvas.getContext("2d");
    const size = Math.min(canvas.clientWidth, canvas.clientHeight);
    if (!ctx || size === 0) return false;
    const density = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.round(canvas.clientWidth * density);
    canvas.height = Math.round(canvas.clientHeight * density);
    ctx.setTransform(density, 0, 0, density, 0, 0);
    ctx.translate(canvas.clientWidth / 2, canvas.clientHeight / 2);

    const theme = (this.theme ??= resolveThemeColours(canvas.parentElement ?? canvas));
    const radius = size / 2 - 14;
    const at = (cents: number, r: number): [number, number] => {
      const turn = (cents / 1200) * 2 * Math.PI - Math.PI / 2;
      return [r * Math.cos(turn), r * Math.sin(turn)];
    };

    ctx.strokeStyle = theme.muted;
    ctx.globalAlpha = 0.45;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.arc(0, 0, radius, 0, 2 * Math.PI);
    ctx.stroke();
    for (let i = 0; i < PIANO; i++) {
      ctx.beginPath();
      ctx.moveTo(...at(i * 100, radius - 5));
      ctx.lineTo(...at(i * 100, radius + 5));
      ctx.stroke();
    }
    ctx.globalAlpha = 1;

    const settled = this.follow(this.scale());
    this.dots.forEach((cents, i) => {
      ctx.fillStyle = i === 0 ? theme.warm : theme.accent;
      ctx.beginPath();
      ctx.arc(...at(cents, radius), i === 0 ? 6 : 4.5, 0, 2 * Math.PI);
      ctx.fill();
    });
    const piece = this.piece();
    if (piece && this.player.playing()) this.sing(ctx, piece, at, radius);
    return (piece !== null && this.player.playing()) || !settled;
  }

  /** Move the dots toward the scale; says whether they are there. */
  private follow(scale: readonly number[]): boolean {
    // Another number of notes has no dot to slide to.
    if (this.dots.length !== scale.length) this.dots = [...scale];
    this.dots = this.dots.map((cents, i) => cents + ((scale[i] ?? cents) - cents) * 0.25);
    return this.dots.every((cents, i) => Math.abs(cents - (scale[i] ?? cents)) < 0.5);
  }

  /** A light for every voice at the note it is on, and a thread to the lowest. */
  private sing(
    ctx: CanvasRenderingContext2D,
    { arrangement, tonicHz }: Piece,
    at: (cents: number, r: number) => [number, number],
    radius: number,
  ): void {
    const now = this.player.now();
    const cents = (hz: number): number => 1200 * Math.log2(hz / tonicHz);
    const lights: { cents: number; strength: number; colour: number }[] = [];
    const { chorus, strikes } = arrangement;
    if (chorus) {
      const point = Math.min(chorus.colour.length - 1, Math.round(now / chorus.stepS));
      for (const line of chorus.lines) {
        lights.push({
          cents: cents(line.hz[point] ?? tonicHz),
          strength: line.gain[point] ?? 0,
          colour: chorus.colour[point] ?? 0.5,
        });
      }
    }
    for (const s of strikes) {
      const age = now - s.startS;
      if (age < 0 || age > s.ringS) continue;
      lights.push({ cents: cents(s.hz), strength: s.gain * Math.exp((-5 * age) / s.ringS), colour: s.colour[0] });
    }
    const loudest = Math.max(1e-6, ...lights.map((l) => l.strength));
    const sounding = lights.filter((l) => l.strength > FAINT * loudest);
    const inner = radius - 13;
    ctx.lineWidth = 1.2;
    sounding.slice(1).forEach((light) => {
      const [first] = sounding;
      if (!first) return;
      ctx.strokeStyle = tint(light.colour, 0.5 * (light.strength / loudest) ** 0.5);
      ctx.beginPath();
      ctx.moveTo(...at(first.cents, inner));
      ctx.quadraticCurveTo(0, 0, ...at(light.cents, inner));
      ctx.stroke();
    });
    for (const light of sounding) {
      const strong = (light.strength / loudest) ** 0.5;
      const [x, y] = at(light.cents, inner);
      const halo = ctx.createRadialGradient(x, y, 0, x, y, 12);
      halo.addColorStop(0, tint(light.colour, 0.9 * strong));
      halo.addColorStop(1, tint(light.colour, 0));
      ctx.fillStyle = halo;
      ctx.beginPath();
      ctx.arc(x, y, 12, 0, 2 * Math.PI);
      ctx.fill();
    }
  }
}
