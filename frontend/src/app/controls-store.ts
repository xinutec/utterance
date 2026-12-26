import { Injectable, inject, signal } from "@angular/core";

import type { Knob, MappingChoice, MoodChoice, Sheets } from "./models";
import { RecordingsApi } from "./recordings-api";

/**
 * What the mapping says it can be asked for, root-provided and fetched once: it
 * cannot change while the page is open. Failure is quiet — the studio waits for
 * it, and says so when the piece cannot be fetched either.
 */
@Injectable({ providedIn: "root" })
export class ControlsStore {
  private readonly api = inject(RecordingsApi);

  readonly knobs = signal<readonly Knob[]>([]);
  readonly mappings = signal<readonly MappingChoice[]>([]);
  readonly moods = signal<readonly MoodChoice[]>([]);
  /** What a part can be to the one it plays over. */
  readonly roles = signal<readonly MoodChoice[]>([]);
  /** How much the map shows of all there is. */
  readonly map = signal<Sheets | null>(null);

  /** Guards against a second request while the first is still in flight. */
  private asked = false;

  /** Fetch them if they have not been fetched. Safe to call from any component. */
  ensure(): void {
    if (this.asked) return;
    this.asked = true;
    this.api.controls().subscribe({
      next: (controls) => {
        this.knobs.set(controls.knobs);
        this.mappings.set(controls.mappings);
        this.moods.set(controls.moods);
        this.roles.set(controls.roles);
        this.map.set(controls.map);
      },
      // Allow a later attempt: the backend may simply not have been up yet.
      error: () => {
        this.asked = false;
      },
    });
  }
}
