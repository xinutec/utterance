import { Pipe, type PipeTransform } from "@angular/core";

/** Seconds as a clock shows them: `1:07`. */
export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** The same, for a page. */
@Pipe({ name: "clock" })
export class Clock implements PipeTransform {
  transform(seconds: number): string {
    return clock(seconds);
  }
}
