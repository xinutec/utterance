import {
  ChangeDetectionStrategy,
  Component,
  type ElementRef,
  afterRenderEffect,
  computed,
  inject,
  viewChild,
} from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";
import { Dialogs } from "@xinutec/ui-scaffold";

import { ControlsStore } from "../../controls-store";
import type { Kept } from "../../models";
import { Feedback } from "../../shared/feedback";
import { NameDialog, type NameAsked } from "../../shared/name-dialog";
import { MoodPicture } from "./mood-picture";
import { type Settings, parts } from "./settings";
import { StudioState } from "./studio-state";

/** One place to start: a mood, for one part, or something kept, with every part in it. */
interface Start {
  readonly name: string;
  readonly about: string;
  readonly settings: Settings;
  /** As written, which says whether it is what plays. */
  readonly query: string;
  readonly kept: Kept | null;
}

/** Where to begin: what was kept for this take, and the moods for the part being shaped. */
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

  constructor() {
    // Another part has other places to start from, and the row may have been scrolled along.
    afterRenderEffect(() => {
      this.state.selected();
      this.row().nativeElement.scrollTo({ left: 0 });
    });
  }

  /** What a part can be to the first comes before what it can be by itself. */
  private readonly moods = computed(() => [
    ...(this.state.selected() > 0 ? this.controls.roles() : []),
    ...this.controls.moods(),
  ]);

  readonly starts = computed<readonly Start[]>(() => [
    ...this.state.kept().map((kept) => {
      const settings = this.state.read(kept.settings);
      const about = "Kept for this take";
      return { name: kept.name, about, settings, query: this.state.write(settings), kept };
    }),
    ...this.moods().map(({ name, about, settings: written }) => {
      const settings = this.state.read(written);
      return { name, about, settings, query: this.state.writeManner(settings), kept: null };
    }),
  ]);

  /** Which of them is playing as it is, and which it was changed from. */
  readonly playing = computed(() => {
    const before = this.state.before();
    const was = parts(before)[this.state.selected()];
    const names = this.starts();
    const like = (whole: string, manner: string): string | undefined =>
      names.find((s) => s.query === (s.kept ? whole : manner))?.name;
    return (
      like(this.state.query(), this.state.manner()) ??
      (was && like(this.state.write(before), this.state.writeManner(was)))
    );
  });

  begin({ kept, settings }: Start): void {
    if (kept) this.state.restore(settings);
    else this.state.pickUp(settings);
  }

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
