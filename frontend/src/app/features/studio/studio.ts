import { Clipboard } from "@angular/cdk/clipboard";
import { Location } from "@angular/common";
import { takeUntilDestroyed, toObservable } from "@angular/core/rxjs-interop";
import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ViewContainerRef,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
} from "@angular/core";
import { MatButtonModule } from "@angular/material/button";
import { MatExpansionModule } from "@angular/material/expansion";
import { MatIconModule } from "@angular/material/icon";
import { MatMenuModule } from "@angular/material/menu";
import { NavigationEnd, NavigationSkipped, Router, RouterLink } from "@angular/router";
import { Dialogs, ScaffoldActions, scaffoldTitle } from "@xinutec/ui-scaffold";
import { filter, throttleTime } from "rxjs";

import { Player } from "../../audio/player";
import { ControlsStore } from "../../controls-store";
import { RecordingsApi } from "../../recordings-api";
import { RecordingsStore } from "../../recordings-store";
import { Feedback } from "../../shared/feedback";
import { NameDialog, type NameAsked } from "../../shared/name-dialog";
import { Controls } from "./controls";
import { Measured } from "./measured";
import { Landscape } from "./landscape";
import { colourOf } from "./look";
import { Parts } from "./parts";
import { readAddress, writeAddress } from "./settings";
import { Stage } from "./stage";
import { StudioState } from "./studio-state";
import { THEATRE, Theatre } from "./theatre";
import { Transport } from "./transport";
import { TrimDialog, type Trimming } from "./trim-dialog";

/**
 * How often the address is written at most, while a hand is moving. Written at every
 * move, a browser stops listening for a while, and the address is left behind.
 */
const ADDRESS_MS = 500;

/** One take as an instrument: the music it makes, playing while it is shaped. */
@Component({
  selector: "app-studio",
  templateUrl: "./studio.html",
  styleUrl: "./studio.scss",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "(document:keydown.space)": "space($event)" },
  imports: [
    Controls,
    Landscape,
    MatButtonModule,
    MatExpansionModule,
    MatIconModule,
    MatMenuModule,
    Measured,
    Parts,
    RouterLink,
    ScaffoldActions,
    Stage,
    Transport,
  ],
  providers: [StudioState],
})
export class Studio {
  readonly state = inject(StudioState);
  readonly store = inject(RecordingsStore);
  private readonly api = inject(RecordingsApi);
  private readonly clipboard = inject(Clipboard);
  private readonly controls = inject(ControlsStore);
  private readonly dialogs = inject(Dialogs);
  private readonly feedback = inject(Feedback);
  private readonly here = inject(ViewContainerRef);
  private readonly location = inject(Location);
  private readonly player = inject(Player);
  private readonly router = inject(Router);

  /** From the route, `take/:id`. */
  readonly id = input.required<string>();

  /** What is known of the take, once the list has come. */
  readonly take = computed(() => this.store.take(this.id()));
  /** The piece, and how much of the recording is heard with it. */
  private readonly heard = computed(() => ({ settings: this.state.query(), blend: this.player.voice() }));
  /** The same as the address says it. */
  private readonly query = computed(() => writeAddress({ ...this.heard(), before: null }));
  readonly download = computed(() => this.api.renderUrl(this.id(), this.query()));
  readonly parts = computed(() => this.api.partsUrl(this.id(), this.state.query()));

  /** The part being shaped, by its colour on the stage. */
  readonly colour = computed(() => colourOf(this.state.selected()));

  /** Whether the picture has the whole screen. */
  readonly watching = signal(false);

  constructor() {
    scaffoldTitle(() => this.take()?.label ?? { text: "Take", provisional: true });
    this.controls.ensure();
    this.store.refresh();

    effect(() => {
      const id = this.id();
      if (this.controls.knobs().length === 0) return;
      untracked(() => {
        const { settings, blend, before } = readAddress(this.location.path().split("?")[1] ?? "");
        this.player.voice.set(blend);
        this.state.open(id, settings, before);
      });
    });

    // The address says what is playing, so a reload and a bookmark come back to it.
    const playing = computed(() => (this.state.id() === null ? null : `${this.id()}?${this.query()}`));
    const address = (): void => {
      if (playing() !== null) this.location.replaceState(`/take/${this.id()}`, this.query());
    };
    toObservable(playing)
      .pipe(
        filter((now) => now !== null),
        throttleTime(ADDRESS_MS, undefined, { leading: true, trailing: true }),
        takeUntilDestroyed(),
      )
      .subscribe(address);
    // A sheet has a place of its own in the history, and the router takes going back from
    // it for going back to the address there was before it changed anything.
    this.router.events.pipe(takeUntilDestroyed()).subscribe((event) => {
      const there = event instanceof NavigationEnd || event instanceof NavigationSkipped;
      if (there && event.url.startsWith(`/take/${this.id()}`)) address();
    });

    inject(DestroyRef).onDestroy(() => {
      this.player.close();
    });
  }

  /** The space bar plays and stops, unless it is pressing or typing something. */
  space(event: Event): void {
    const { target } = event;
    const busy =
      target instanceof HTMLElement &&
      target.closest("button, a, input, textarea, [role='button'], [role='menuitem']") !== null;
    if (busy) return;
    event.preventDefault();
    this.player.toggle();
  }

  watch(): void {
    this.watching.set(true);
    // Opened from here, so that it has this page's state.
    this.dialogs
      .open(Theatre, { ...THEATRE, viewContainerRef: this.here })
      .afterClosed()
      .subscribe(() => {
        this.watching.set(false);
      });
  }

  copyLink(): void {
    // With what it is compared with, so that both people hear the same two things.
    const before = this.state.changed() ? this.state.write(this.state.before()) : null;
    const query = writeAddress({ ...this.heard(), before });
    const copied = this.clipboard.copy(`${window.location.origin}/take/${this.id()}?${query}`);
    this.feedback.tell(copied ? "Link copied" : "The link could not be copied");
  }

  rename(): void {
    const take = this.take();
    if (!take) return;
    const asked: NameAsked = { title: "Rename", label: "Name", name: take.label, action: "Rename" };
    this.dialogs
      .open<NameDialog, NameAsked, string>(NameDialog, { data: asked })
      .afterClosed()
      .subscribe((label) => {
        if (label !== undefined) this.store.amend(take, { label });
      });
  }

  trim(): void {
    const take = this.take();
    if (!take) return;
    this.player.pause();
    const trimming: Trimming = { take, query: this.query() };
    this.dialogs.open(TrimDialog, { data: trimming });
  }

  toggleVoice(): void {
    const take = this.take();
    if (take) this.store.amend(take, { role: take.role === "calibration" ? "material" : "calibration" });
  }

  remove(): void {
    const take = this.take();
    if (!take) return;
    this.store.remove(take);
    void this.router.navigate(["/"]);
  }
}
