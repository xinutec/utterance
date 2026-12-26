import { ChangeDetectionStrategy, Component, DOCUMENT, DestroyRef, effect, inject, signal } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatDialogClose, type MatDialogConfig } from "@angular/material/dialog";
import { MatIconModule } from "@angular/material/icon";
import { ScreenAwake } from "@xinutec/ui-harness/awake";

import { Player } from "../../audio/player";
import { Clock } from "../../shared/clock.pipe";
import { MapPad } from "./map-pad";
import { Stage } from "./stage";
import { StudioState } from "./studio-state";

/** Edge to edge, whatever size a dialog would like to be. */
export const THEATRE: MatDialogConfig = {
  panelClass: "theatre",
  width: "100vw",
  maxWidth: "100vw",
  height: "100dvh",
  maxHeight: "100dvh",
  autoFocus: "dialog",
};

/** The piece over the whole screen, to watch or to play with one finger. The screen stays on while it plays. */
@Component({
  selector: "app-theatre",
  templateUrl: "./theatre.html",
  styleUrl: "./theatre.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[class.played]": "played()" },
  imports: [Clock, MapPad, MatButtonModule, MatDialogClose, MatIconModule, Stage],
})
export class Theatre {
  readonly player = inject(Player);
  readonly state = inject(StudioState);

  /** Whether the map is there as well, to play it on. */
  readonly played = signal(false);

  constructor() {
    const awake = new ScreenAwake(inject(DOCUMENT));
    awake.start();
    effect(() => {
      void awake.set(this.player.playing());
    });
    inject(DestroyRef).onDestroy(() => {
      awake.stop();
    });
  }
}
