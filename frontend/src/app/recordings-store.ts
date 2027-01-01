import { Injectable, computed, inject, signal } from "@angular/core";

import type { RecordingDetail, RecordingMeta, Role, SpeakerCorner } from "./models";
import { ApiError, RecordingsApi, UNEXPLAINED } from "./recordings-api";
import { Feedback } from "./shared/feedback";

/**
 * The collection of takes, root-provided so it outlives any page — a
 * component-owned list would blank on every navigation.
 */
@Injectable({ providedIn: "root" })
export class RecordingsStore {
  private readonly api = inject(RecordingsApi);
  private readonly feedback = inject(Feedback);

  private readonly stored = signal<readonly RecordingMeta[]>([]);
  /** Takes deleted but still inside their Undo window: hidden, not yet gone. */
  private readonly leaving = signal<ReadonlySet<string>>(new Set());
  readonly recordings = computed(() => this.stored().filter((take) => !this.leaving().has(take.id)));
  /** Whether the list has arrived at all: until then, none is not nothing. */
  readonly listed = signal(false);
  readonly selected = signal<RecordingDetail | null>(null);

  /**
   * This speaker's own vowel corners, beside the take list: they describe the
   * speaker, not a take. Empty until the guided vowels are recorded.
   */
  readonly corners = signal<readonly SpeakerCorner[]>([]);
  /** True while a request that the person is waiting on is in flight. */
  readonly busy = signal(false);
  readonly error = signal<string | null>(null);

  refresh(): void {
    this.api.list().subscribe({
      next: (list) => {
        this.stored.set(list);
        this.listed.set(true);
      },
      error: (err: unknown) => {
        this.fail(err);
      },
    });
    this.refreshCorners();
  }

  /**
   * Re-read the speaker's corners — part of `refresh`, which every change to
   * the calibration set ends in. A failure keeps the old corners quietly: the
   * chart falls back to generic positions and says so.
   */
  private refreshCorners(): void {
    this.api.speakerCorners().subscribe({
      next: (speaker) => {
        this.corners.set(speaker.corners);
      },
      // dev-lint: allow-ignored-error keeps the old corners; the chart falls back to generic positions and says so
      error: () => {},
    });
  }

  /** Counts the takes asked for: an answer about any but the last is dropped. */
  private opening = 0;

  /** Load a take's voiceprint, for its screen and for the calibration check. */
  open(id: string): void {
    const mine = ++this.opening;
    this.busy.set(true);
    this.error.set(null);
    this.api.get(id).subscribe({
      next: (detail) => {
        if (mine !== this.opening) return;
        this.selected.set(detail);
        this.busy.set(false);
      },
      error: (err: unknown) => {
        if (mine === this.opening) this.fail(err);
      },
    });
  }

  /** Send again what did not get through: nobody can sing the same thing twice. */
  readonly again = signal<(() => void) | null>(null);

  /** Store a take; `stored` hears its id, to go there. */
  upload(wav: Blob, label: string, role: Role = "material", stored?: (id: string) => void): void {
    this.busy.set(true);
    this.clearError();
    this.api.upload(wav, label, role).subscribe({
      next: (meta) => {
        this.add(meta, stored);
      },
      error: (err: unknown) => {
        this.fail(err);
        this.again.set(() => {
          this.upload(wav, label, role, stored);
        });
      },
    });
  }

  /** Make another take of a piece of one; `stored` hears its id, to go there. */
  cut(take: RecordingMeta, fromS: number, toS: number, stored: (id: string) => void): void {
    this.busy.set(true);
    this.clearError();
    this.api.cut(take.id, fromS, toS).subscribe({
      next: (meta) => {
        this.add(meta, stored);
      },
      error: (err: unknown) => {
        this.fail(err);
      },
    });
  }

  /** Listed at once, so the screen it opens on knows its name. */
  private add(meta: RecordingMeta, stored?: (id: string) => void): void {
    this.busy.set(false);
    this.stored.update((list) => [meta, ...list.filter((take) => take.id !== meta.id)]);
    stored?.(meta.id);
    this.refresh();
  }

  /**
   * Rename a take, or say whether it defines the voice. Refreshes the whole list,
   * since a role changes the scale, the vowel space and the tonic.
   */
  amend(meta: RecordingMeta, change: { label?: string; role?: Role }): void {
    this.error.set(null);
    this.api.amend(meta.id, change).subscribe({
      next: (now) => {
        this.stored.update((list) => list.map((take) => (take.id === now.id ? now : take)));
        if (this.selected()?.meta.id === meta.id) this.open(meta.id);
        this.refresh();
      },
      error: (err: unknown) => {
        this.fail(err);
      },
    });
  }

  /** What is known about a take, once the list has arrived. */
  take(id: string): RecordingMeta | undefined {
    return this.recordings().find((take) => take.id === id);
  }

  /**
   * Hide a take and delete it only once Undo has not been taken: the audio is
   * the one thing here that cannot be re-derived.
   */
  remove(meta: RecordingMeta): void {
    this.leaving.update((ids) => new Set(ids).add(meta.id));
    if (this.selected()?.meta.id === meta.id) this.selected.set(null);
    this.feedback.undo(
      `Deleted ${meta.label}`,
      () => {
        this.release(meta.id);
      },
      () => {
        this.api.delete(meta.id).subscribe({
          next: () => {
            // Dropped before it is released, so it does not flash back
            // while the list reloads.
            this.stored.update((list) => list.filter((take) => take.id !== meta.id));
            this.release(meta.id);
            this.refresh();
          },
          error: (err: unknown) => {
            this.release(meta.id);
            this.fail(err);
          },
        });
      },
    );
  }

  /** End `id`'s Undo window, whichever way it ended. */
  private release(id: string): void {
    this.leaving.update((ids) => {
      const rest = new Set(ids);
      rest.delete(id);
      return rest;
    });
  }

  clearError(): void {
    this.error.set(null);
    this.again.set(null);
  }

  private fail(err: unknown): void {
    this.busy.set(false);
    this.error.set(explain(err));
  }
}

/**
 * What to tell a person about a failure: what happened and what to do. A rejected
 * recording uses the backend's message, which says how short it was.
 */
export function explain(err: unknown): string {
  if (!(err instanceof ApiError)) return UNEXPLAINED;
  const { failure } = err;
  switch (failure.kind) {
    case "offline":
      return "The server is not answering. Check the connection and try again.";
    case "rejected":
      return failure.message;
    case "server":
      return `Something went wrong on the server (${failure.code}). Nothing was lost.`;
    case "unknown":
      return failure.message;
  }
}
