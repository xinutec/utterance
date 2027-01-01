import {
  ChangeDetectionStrategy,
  Component,
  type ElementRef,
  Injector,
  ViewContainerRef,
  afterNextRender,
  computed,
  inject,
  viewChild,
} from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatButtonToggleModule } from "@angular/material/button-toggle";
import { MatIconModule } from "@angular/material/icon";
import { Dialogs, Sheets } from "@xinutec/ui-scaffold";

import { Recorder } from "../../audio/recorder";
import { ControlsStore } from "../../controls-store";
import type { RecordingMeta } from "../../models";
import { RecordingsStore } from "../../recordings-store";
import { clock } from "../../shared/clock.pipe";
import { JoinSheet, type Joining } from "./join-sheet";
import { type Dial, KnobRow } from "./knob-row";
import { colourOf } from "./look";
import { type Joined, type Manner, type PartSettings, mostRounds, parts } from "./settings";
import { StudioState } from "./studio-state";
import { TrimDialog, type Trimming } from "./trim-dialog";

/** Rounds worth offering: there may be more, from a long part over a short one. */
const ROUNDS = 24;

/** How finely it can be said when a part joins in, in rounds. */
const STEP = 0.05;

/** One part, as its row shows it. */
interface Row {
  readonly which: number;
  readonly name: string;
  /** What it plays as, and when. */
  readonly about: string;
  readonly colour: string;
  readonly part: PartSettings;
  /** What it is made from, as long as there is such a take. */
  readonly take: RecordingMeta | undefined;
  /** What the first part has no need of. */
  readonly joined: Joined | null;
  /** What it is to the first, unless it has become something else. */
  readonly role: Role | undefined;
}

/** What a part can be to the one it plays over. */
interface Role {
  readonly name: string;
  readonly manner: Manner;
  /** As written, which says whether a part is that. */
  readonly query: string;
}

/** The parts of the piece, one of them being shaped, and ways to have another. */
@Component({
  selector: "app-parts",
  templateUrl: "./parts.html",
  styleUrl: "./parts.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KnobRow, MatButtonModule, MatButtonToggleModule, MatIconModule],
})
export class Parts {
  readonly state = inject(StudioState);
  private readonly controls = inject(ControlsStore);
  private readonly dialogs = inject(Dialogs);
  private readonly here = inject(ViewContainerRef);
  private readonly sheets = inject(Sheets);
  private readonly store = inject(RecordingsStore);

  private readonly injector = inject(Injector);

  private readonly list = viewChild<ElementRef<HTMLElement>>("list");

  readonly canRecord = Recorder.supported;

  /** Seconds in a round of the first part, once there is music. */
  private readonly roundS = computed(() => this.state.music()?.[0].part.roundS ?? 0);

  readonly roles = computed<readonly Role[]>(() =>
    this.controls.roles().map(({ name, settings }) => {
      const manner = this.state.read(settings);
      return { name, manner, query: this.state.writeManner(manner) };
    }),
  );

  readonly rows = computed<readonly Row[]>(() => {
    const { over } = this.state.settings();
    return parts(this.state.settings()).map((part, which) => {
      const joined = over[which - 1] ?? null;
      const take = this.store.take(joined?.take ?? this.state.id() ?? "");
      const played = this.controls.mappings().filter((m) => part.mapping.includes(m.name));
      return {
        which,
        name: take?.label ?? "A take",
        take,
        about: `${played.map((m) => m.label).join(" and ")} · ${this.when(which, joined)}`,
        colour: colourOf(which),
        part,
        joined,
        role: this.roles().find(({ query }) => query === this.state.writeManner(part)),
      };
    });
  });

  readonly level: Dial = {
    label: "How loud",
    ends: ["Faint", "Full"],
    min: 0.1,
    max: 1,
    step: 0.05,
    unit: "%",
    default: 1,
    about: "How loud it is against the other parts. All of them together are as loud as one alone.",
  };

  readonly start = computed<Dial>(() => ({
    label: "Joins in",
    ends: ["At once", "Late"],
    min: 0,
    max: this.state.settings().rounds - STEP,
    step: STEP,
    unit: "",
    default: 0,
    about: "When it is heard first, each time the piece begins.",
  }));

  readonly rounds = computed<Dial>(() => ({
    label: "Length",
    ends: ["Once round", "Long"],
    min: 1,
    max: Math.max(Math.min(ROUNDS, mostRounds(this.roundS())), this.state.settings().rounds),
    step: 1,
    unit: "",
    default: 1,
    about: "How many times the first part comes round before the piece begins again. The file you download is as long.",
  }));

  readonly after = (rounds: number): string => clock(rounds * this.roundS());
  readonly length = (rounds: number): string => `${rounds}× · ${clock(rounds * this.roundS())}`;

  /** Have another take over this one: sung now, or one there is. */
  join(sing: boolean): void {
    this.sheets
      .open<JoinSheet, boolean, Joining>(JoinSheet, { data: sing, disableClose: sing })
      .afterDismissed()
      .subscribe((joining) => {
        if (!joining) return;
        this.state.join(joining.take, joining.role, joining);
        // Whoever has just made a part wants to see it, clear of the player above.
        afterNextRender(
          () => this.list()?.nativeElement.lastElementChild?.scrollIntoView({ block: "end", behavior: "smooth" }),
          { injector: this.injector },
        );
      });
  }

  /** Say what a part is to play of its take. */
  trim(which: number, take: RecordingMeta): void {
    const data: Trimming = { which, take };
    this.dialogs.open(TrimDialog, { data, viewContainerRef: this.here });
  }

  /** How often a part is heard. */
  private when(which: number, joined: Joined | null): string {
    if (!joined) return `${clock(this.roundS())} a round`;
    if (joined.returns === "freely") return "in its own time";
    // As the backend has it, which said how far apart its rounds are.
    const rounds = this.state.music()?.[which]?.part.plays.rounds ?? [];
    const [first, second] = rounds;
    const every = first && second ? Math.round((second.startS - first.startS) / this.roundS()) : 1;
    return every > 1 ? `every ${every} rounds` : "every round";
  }
}
