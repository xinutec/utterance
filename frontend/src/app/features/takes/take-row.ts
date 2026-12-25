import { DatePipe } from "@angular/common";
import { ChangeDetectionStrategy, Component, type ElementRef, inject, input, viewChild } from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatIconModule } from "@angular/material/icon";
import { MatMenuModule } from "@angular/material/menu";
import { RouterLink } from "@angular/router";
import { Dialogs } from "@xinutec/ui-scaffold";

import type { RecordingMeta } from "../../models";
import { RecordingsStore } from "../../recordings-store";
import { paintCanvas } from "../../shared/canvas";
import { Clock } from "../../shared/clock.pipe";
import { NameDialog, type NameAsked } from "../../shared/name-dialog";
import { tint } from "../studio/look";
import { drawNight } from "../studio/stage-picture";

/**
 * One take in a list, by its shape: as tall as it is loud and as bright as it is
 * high, which tells two takes apart sooner than their names do.
 */
@Component({
  selector: "app-take-row",
  templateUrl: "./take-row.html",
  styleUrl: "./take-row.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Clock, DatePipe, MatButtonModule, MatIconModule, MatMenuModule, RouterLink],
})
export class TakeRow {
  private readonly dialogs = inject(Dialogs);
  private readonly store = inject(RecordingsStore);

  readonly take = input.required<RecordingMeta>();

  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>("canvas");

  constructor() {
    paintCanvas(this.canvas, ({ ctx, width, height }) => {
      const { level, pitch } = this.take().sketch;
      drawNight(ctx, width, height);
      const each = width / Math.max(1, level.length);
      // Between two notes the colour stays with the last one.
      let colour = 0.4;
      level.forEach((loud, i) => {
        const sung = pitch[i] ?? null;
        if (sung !== null) colour = sung / 100;
        const tall = Math.max(1.2, (loud / 100) ** 1.5 * (height - 8));
        ctx.fillStyle = tint(colour, sung === null ? 0.35 : 0.95, 0.1);
        ctx.fillRect(i * each, (height - tall) / 2, each * 0.7, tall);
      });
    });
  }

  rename(): void {
    const take = this.take();
    const asked: NameAsked = { title: "Rename", label: "Name", name: take.label, action: "Rename" };
    this.dialogs
      .open<NameDialog, NameAsked, string>(NameDialog, { data: asked })
      .afterClosed()
      .subscribe((label) => {
        if (label !== undefined) this.store.amend(take, { label });
      });
  }

  toggleVoice(): void {
    const take = this.take();
    this.store.amend(take, { role: take.role === "calibration" ? "material" : "calibration" });
  }

  remove(): void {
    this.store.remove(this.take());
  }
}
