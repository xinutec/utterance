import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";

import type { Group, Knob } from "../../models";
import { KnobRow } from "./knob-row";
import { StudioState } from "./studio-state";
import { Wheel } from "./wheel";

/** The groups a page sorts knobs by, in the order music is made. */
const GROUPS: readonly { readonly group: Group; readonly title: string }[] = [
  { group: "harmony", title: "Harmony" },
  { group: "movement", title: "Movement" },
  { group: "tone", title: "Tone" },
];

/** Every control, sorted by what it changes in what is heard. */
@Component({
  selector: "app-controls",
  templateUrl: "./controls.html",
  styleUrl: "./controls.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KnobRow, MatButtonModule, MatIconModule, Wheel],
})
export class Controls {
  readonly state = inject(StudioState);

  readonly scale = computed(() => this.state.music()?.[this.state.selected()]?.part.scale ?? []);

  /** Groups whose finer knobs are on show. */
  readonly open = signal<ReadonlySet<Group>>(new Set());

  readonly groups = computed(() =>
    GROUPS.map(({ group, title }) => {
      const knobs = this.state.knobs().filter((k) => k.group === group);
      const finer = knobs.filter((k) => !k.primary);
      return {
        group,
        title,
        main: knobs.filter((k) => k.primary),
        finer,
        // A closed drawer must not hide that something in it was moved.
        moved: finer.filter((k) => this.moved(k)).length,
        open: this.open().has(group),
      };
    }),
  );

  toggle(group: Group): void {
    this.open.update((open) => {
      const next = new Set(open);
      if (!next.delete(group)) next.add(group);
      return next;
    });
  }

  private moved(knob: Knob): boolean {
    return this.state.value(knob) !== knob.default;
  }
}
