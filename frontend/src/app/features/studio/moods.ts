import { ChangeDetectionStrategy, Component, type ElementRef, computed, inject, viewChild } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";
import { Dialogs } from "@xinutec/ui-scaffold";

import { ControlsStore } from "../../controls-store";
import type { Kept } from "../../models";
import { Feedback } from "../../shared/feedback";
import { NameDialog, type NameAsked } from "../../shared/name-dialog";
import { MoodPicture } from "./mood-picture";
import type { Settings } from "./settings";
import { StudioState } from "./studio-state";

/** One place to start: a mood, or something kept. */
interface Start {
  readonly name: string;
  readonly about: string;
  readonly settings: Settings;
  /** The settings as written, which says whether they are the ones playing. */
  readonly query: string;
  readonly kept: Kept | null;
}

/** Where to begin: what was kept for this take, and the moods. */
@Component({
  selector: "app-moods",
  templateUrl: "./moods.html",
  styleUrl: "./moods.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [MatButtonModule, MatIconModule, MoodPicture],
})
export class Moods {
  readonly state = inject(StudioState);
  private readonly controls = inject(ControlsStore);
  private readonly dialogs = inject(Dialogs);
  private readonly feedback = inject(Feedback);

  private readonly row = viewChild.required<ElementRef<HTMLElement>>("row");

  readonly knobs = this.controls.knobs;

  readonly starts = computed<readonly Start[]>(() => {
    const start = (name: string, about: string, written: string, kept: Kept | null): Start => {
      const settings = this.state.read(written);
      return { name, about, settings, query: this.state.write(settings), kept };
    };
    return [
      ...this.state.kept().map((k) => start(k.name, "Kept for this take", k.settings, k)),
      ...this.controls.moods().map((m) => start(m.name, m.about, m.settings, null)),
    ];
  });

  /** Which of them is playing as it is, and which it was changed from. */
  readonly playing = computed(() => {
    const now = this.state.query();
    const from = this.state.write(this.state.before());
    const names = this.starts();
    return names.find((s) => s.query === now)?.name ?? names.find((s) => s.query === from)?.name;
  });

  keep(): void {
    const name = this.playing();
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
          // Where it now is: at the front of a row that may have been scrolled along.
          this.row().nativeElement.scrollTo({ left: 0, behavior: "smooth" });
        });
      });
  }

  forget(kept: Kept): void {
    this.state.unkeep(kept, (message) => {
      this.feedback.tell(message);
    });
  }
}
