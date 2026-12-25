import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatButtonToggleModule } from "@angular/material/button-toggle";
import { MatIconModule } from "@angular/material/icon";
import { MatSliderModule } from "@angular/material/slider";

import { Player } from "../../audio/player";
import { Clock } from "../../shared/clock.pipe";
import { StudioState } from "./studio-state";

/** Playing, stopping, and hearing one thing against another. */
@Component({
  selector: "app-transport",
  templateUrl: "./transport.html",
  styleUrl: "./transport.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Clock, MatButtonModule, MatButtonToggleModule, MatIconModule, MatSliderModule],
})
export class Transport {
  readonly player = inject(Player);
  readonly state = inject(StudioState);

  /** What a listener would notice, in a line. */
  readonly noticed = computed(() => {
    const noticed = this.state.noticed();
    if (!noticed || !this.state.changed()) return null;
    if (noticed.verdict === "same") return "sounds the same";
    const words = noticed.words.slice(0, 4).join(", ");
    // Named is what holds throughout; what comes and goes has no one name.
    if (words === "") return noticed.verdict === "slight" ? "a shade different" : "different in places";
    return noticed.verdict === "slight" ? `a little ${words}` : words;
  });

  /** From the music toward the recording, while the hand moves and not only once it stops. */
  blend(event: Event): void {
    if (event.target instanceof HTMLInputElement) this.player.voice.set(event.target.valueAsNumber);
  }

  hear(before: boolean): void {
    this.state.hearingBefore.set(before);
  }
}
