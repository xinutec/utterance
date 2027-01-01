import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatButtonToggleModule } from "@angular/material/button-toggle";
import { MatIconModule } from "@angular/material/icon";
import { MatTooltipModule } from "@angular/material/tooltip";
import { Dialogs } from "@xinutec/ui-scaffold";

import { ControlsStore } from "../../controls-store";
import type { Kept, Mapping } from "../../models";
import { Feedback } from "../../shared/feedback";
import { NameDialog, type NameAsked } from "../../shared/name-dialog";
import { MapPad } from "./map-pad";
import { parts } from "./settings";
import { apart } from "./sound-map";
import { StudioState } from "./studio-state";

/** A picture for each mapping. `Record`, so that one added in Rust needs one here. */
const ICONS: Readonly<Record<Mapping, string>> = {
  field: "waves",
  tonnetz: "layers",
  notes: "notifications",
};

/** Nearer to one mood than this share of the way to the next, it is by that one and not between two. */
const NEAR = 0.4;

/** What the part being shaped is made of and where it lies on the map, and what was kept. */
@Component({
  selector: "app-landscape",
  templateUrl: "./landscape.html",
  styleUrl: "./landscape.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [MapPad, MatButtonModule, MatButtonToggleModule, MatIconModule, MatTooltipModule],
})
export class Landscape {
  readonly state = inject(StudioState);
  private readonly dialogs = inject(Dialogs);
  private readonly feedback = inject(Feedback);
  private readonly table = inject(ControlsStore);

  readonly mappings = computed(() => this.table.mappings().map((m) => ({ ...m, icon: ICONS[m.name] })));
  readonly made = computed(() => [...this.state.part().mapping]);

  /** Where the part being shaped is, by the moods round about. */
  readonly where = computed(() => {
    if (this.state.draws() !== null) return "Move the dot, and it will do the same again by itself.";
    if (this.state.early() !== null) return "On its way over the map, then it stays.";
    if (this.state.part().path) return "On its way over the map, over and over.";
    const moods = this.state.moods();
    const here = moods.find(({ query }) => query === this.state.manner());
    if (here) return `${here.name}: ${here.about.charAt(0).toLowerCase()}${here.about.slice(1)}`;
    const at = this.state.places()[this.state.selected()];
    if (!at) return "";
    const [one, other] = moods
      .map((mood) => ({ name: mood.name, away: apart(mood.at, at) }))
      .sort((a, b) => a.away - b.away);
    if (!one || !other) return "";
    return one.away < NEAR * other.away ? `By ${one.name}` : `Between ${one.name} and ${other.name}`;
  });

  /** What was kept for this take, every part of it. */
  readonly kept = computed(() =>
    this.state.kept().map((kept) => {
      const settings = this.state.read(kept.settings);
      return { kept, settings, playing: this.state.write(settings) === this.state.query() };
    }),
  );

  play(mappings: Mapping[]): void {
    this.state.play(mappings);
  }

  keep(): void {
    const name = this.from();
    const asked: NameAsked = {
      title: "Keep this",
      label: "Name",
      // Its own name again would write over what it was changed from.
      name: name === undefined ? "" : `${name}, changed`,
      action: "Keep",
    };
    this.dialogs
      .open<NameDialog, NameAsked, string>(NameDialog, { data: asked })
      .afterClosed()
      .subscribe((given) => {
        if (given === undefined) return;
        this.state.keep(given, (trouble) => {
          this.feedback.tell(trouble ?? `Kept as ${given}`);
        });
      });
  }

  forget(kept: Kept): void {
    this.state.unkeep(kept, (message) => {
      this.feedback.tell(message);
    });
  }

  /** What plays by its name, or what it was changed from: something kept, or a mood. */
  private from(): string | undefined {
    const before = this.state.before();
    const was = parts(before)[this.state.selected()];
    const named = (whole: string, manner: string | null | undefined): string | undefined =>
      this.kept().find(({ settings }) => this.state.write(settings) === whole)?.kept.name ??
      this.state.moods().find((mood) => mood.query === manner)?.name;
    return (
      named(this.state.query(), this.state.manner()) ??
      named(this.state.write(before), was && this.state.writeManner(was))
    );
  }
}
