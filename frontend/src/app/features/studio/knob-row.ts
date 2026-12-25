import { ChangeDetectionStrategy, Component, computed, inject, input, signal } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";
import { MatSliderModule } from "@angular/material/slider";

import type { Knob } from "../../models";
import { StudioState } from "./studio-state";

/**
 * One knob: what it is called, what each end sounds like, and where it stands.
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
  private readonly state = inject(StudioState);

  readonly knob = input.required<Knob>();

  readonly value = computed(() => this.state.value(this.knob()));
  readonly moved = computed(() => this.value() !== this.knob().default);
  readonly reading = computed(() => reading(this.value(), this.knob()));
  /** Where it starts, as a share of the way along, to mark on the track. */
  readonly start = computed(() => {
    const { min, max, default: at } = this.knob();
    return (at - min) / (max - min);
  });

  /** Whether what it does is being explained. */
  readonly open = signal(false);

  /** For the bubble over the thumb, which Material asks with the bare number. */
  readonly inWords = (value: number): string => reading(value, this.knob());

  turn(value: number): void {
    this.state.turn(this.knob(), value);
  }

  /** Material says what a slider was set to when it is let go; this is on the way there. */
  drag(event: Event): void {
    if (event.target instanceof HTMLInputElement) this.turn(event.target.valueAsNumber);
  }

  reset(): void {
    this.state.turn(this.knob(), this.knob().default);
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
