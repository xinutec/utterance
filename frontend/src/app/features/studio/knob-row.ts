import { ChangeDetectionStrategy, Component, computed, input, output, signal } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";
import { MatSliderModule } from "@angular/material/slider";

import type { Knob } from "../../models";

/** Something that can be turned: a knob of the backend's, or anything else that has as much to say. */
export type Dial = Pick<Knob, "label" | "ends" | "min" | "max" | "step" | "unit" | "default" | "about">;

/**
 * One slider: what it is called, what each end sounds like, and where it stands.
 * Everything it says comes with the knob, so one added in Rust needs nothing here.
 */
@Component({
  selector: "app-knob-row",
  templateUrl: "./knob-row.html",
  styleUrl: "./knob-row.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [MatButtonModule, MatIconModule, MatSliderModule],
})
export class KnobRow {
  readonly knob = input.required<Dial>();
  readonly value = input.required<number>();
  /** What to call a value, where the knob's own unit does not say it. */
  readonly words = input<(value: number) => string>();
  /** Whether it moves by itself, and a hand cannot turn it. */
  readonly goes = input(false);
  readonly turned = output<number>();

  readonly moved = computed(() => this.value() !== this.knob().default);
  /** Also for the bubble over the thumb, which Material asks with the bare number. */
  readonly inWords = computed(() => {
    const knob = this.knob();
    return this.words() ?? ((value: number): string => reading(value, knob));
  });
  readonly reading = computed(() => this.inWords()(this.value()));
  /** Where it starts, as a share of the way along, to mark on the track. */
  readonly start = computed(() => {
    const { min, max, default: at } = this.knob();
    return (at - min) / (max - min);
  });

  /** Whether what it does is being explained. */
  readonly open = signal(false);

  /** Material says what a slider was set to when it is let go; this is on the way there. */
  drag(event: Event): void {
    if (event.target instanceof HTMLInputElement) this.turned.emit(event.target.valueAsNumber);
  }
}

/** A value as somebody would say it: `40%`, `0.4×`, `2.5 s`, `7`. */
export function reading(value: number, { unit, step }: Pick<Knob, "unit" | "step">): string {
  if (unit === "%") return `${Math.round(value * 100)}%`;
  // As many digits as its smallest step has, and none that are always nought.
  const digits = Math.max(0, Math.ceil(-Math.log10(step) - 1e-9));
  const number = String(Number(value.toFixed(digits)));
  if (unit === "") return number;
  return unit === "×" ? `${number}×` : `${number} ${unit}`;
}
