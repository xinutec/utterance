import { Injectable, computed, effect, inject, signal } from "@angular/core";

import { RecordingsApi } from "../recordings-api";
import { type Music, type Playing, carriedOver, durationOf, inStep, roundsAt } from "./music";
import { Ensemble, type Hall, SAMPLE_RATE, type Voice, openHall } from "./performance";
import { useAudioFor } from "./session";
import { Recordings } from "./telling";
import { decodePcm } from "./wav";

/** How far ahead strikes and consonants are put on. Past the second a page in the background is woken only once in. */
const AHEAD_S = 2.5;
const TICK_MS = 250;

/** Before a performance begins, for the browser to build it in. */
const LEAD_S = 0.06;

/** One piece giving way to another, and a piece starting or stopping under a hand. */
const CROSSFADE_S = 0.18;
const TOUCH_S = 0.03;

/** The room goes on ringing this long after the last note. */
const TAIL_S = 3;

/**
 * Plays music, live: one piece can be put in place of another without a pause, at the
 * same moment of it, which is what makes a slider something to play with.
 *
 * Root-provided because a page has one pair of speakers. Whoever loads music closes the
 * player when they leave.
 */
@Injectable({ providedIn: "root" })
export class Player {
  private readonly api = inject(RecordingsApi);

  readonly playing = signal(false);
  /** Seconds into the piece, a few times a second. A picture asks `now()` instead. */
  readonly at = signal(0);
  readonly loops = signal(true);
  /** From the music alone at 0 to the recordings alone at 1. */
  readonly voice = signal(0);
  /** Why nothing sounds, when it should. */
  readonly trouble = signal<string | null>(null);

  private readonly loaded = signal<Music | null>(null);
  readonly durationS = computed(() => {
    const music = this.loaded();
    return music ? durationOf(music) : 0;
  });
  /** Seconds in a round of the first part, and how many parts there are. */
  readonly roundS = computed(() => this.loaded()?.[0].part.roundS ?? 0);
  readonly parts = computed(() => this.loaded()?.length ?? 0);

  private stage: Stage | null = null;
  private opening: Promise<Stage> | null = null;
  private current: Ensemble | null = null;
  /** Where in the piece the current performance took over; -1 for an encore, which follows on from the end. */
  private from = 0;
  /** The same piece again, already put on for when this one ends. */
  private encore: Ensemble | null = null;
  /** The time before, of which a part may still be sounding that began late. */
  private last: Ensemble | null = null;
  private timer: ReturnType<typeof setInterval> | null = null;
  private silence: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    effect(() => {
      this.balance(this.voice());
    });
  }

  /** Play this music from now on, from the same place in it. */
  load(music: Music): void {
    const before = this.loaded();
    const soon = this.soon();
    // Where the old one will have got to when the new one takes over.
    const reached = (this.playing() ? this.current?.position(soon) : null) ?? this.at();
    this.loaded.set(music);
    if (this.playing() && inStep(before, music)) {
      // What has not changed need not stop.
      for (const sounding of [this.last, this.current]) {
        sounding?.play(voices(music), soon, CROSSFADE_S);
        sounding?.schedule(soon + AHEAD_S);
      }
      this.encore?.leave(soon, 0);
      this.encore = null;
      this.accompany();
      return;
    }
    const at = carriedOver(before, music, reached);
    if (this.playing()) this.perform(at, CROSSFADE_S);
    else this.at.set(at);
  }

  async play(): Promise<void> {
    if (this.playing() || !this.loaded()) return;
    this.trouble.set(null);
    try {
      // Asked for inside the tap that wants it, which is when a phone allows it.
      const stage = await this.open();
      await stage.ctx.resume();
    } catch {
      this.trouble.set("The sound could not be started. Check the connection and try again.");
      return;
    }
    if (this.silence) clearTimeout(this.silence);
    this.playing.set(true);
    // From the start again, where it was left at the end.
    const ended = this.at() >= this.durationS() - 0.05;
    this.perform(ended ? 0 : this.at(), TOUCH_S);
    this.timer ??= setInterval(() => {
      this.tick();
    }, TICK_MS);
  }

  pause(): void {
    if (!this.playing()) return;
    this.at.set(this.now());
    this.rest();
  }

  toggle(): void {
    if (this.playing()) this.pause();
    else void this.play();
  }

  /** Go to `share` of the way through. */
  seek(share: number): void {
    const at = Math.min(1, Math.max(0, share)) * this.durationS();
    this.at.set(at);
    if (this.playing()) this.perform(at, TOUCH_S);
  }

  /** How many rounds of the first part have gone by, parts of one included, after so many seconds. */
  rounds(seconds = this.now()): number {
    const music = this.loaded();
    return music ? roundsAt(music, seconds) : 0;
  }

  /** Whether the piece came round by itself since it was last begun somewhere. */
  get again(): boolean {
    return this.from < 0;
  }

  /** Seconds into the piece at this instant, as it comes out of the speaker. */
  now(): number {
    const { stage, current } = this;
    if (!this.playing() || !stage || !current) return this.at();
    const heard = stage.ctx.currentTime - (stage.ctx.outputLatency || stage.ctx.baseLatency || 0);
    const at = current.position(heard);
    const duration = this.durationS();
    // Until an encore's first note comes out, what does is the end of the piece.
    if (at < 0 && this.from < 0) return duration + at;
    return Math.min(Math.max(at, this.from, 0), duration);
  }

  /** Stop, and forget the piece. */
  close(): void {
    this.rest();
    this.loaded.set(null);
    this.at.set(0);
    this.voice.set(0);
    this.trouble.set(null);
  }

  private rest(): void {
    this.playing.set(false);
    if (this.timer) clearInterval(this.timer);
    this.timer = null;
    const { stage } = this;
    if (!stage) return;
    this.clear(stage.ctx.currentTime, TOUCH_S);
    this.silence = setTimeout(() => {
      void stage.ctx.suspend();
    }, TAIL_S * 1000);
  }

  /** Have the piece sound from `at`, over whatever sounds now. */
  private perform(at: number, fadeS: number): void {
    const { stage } = this;
    const music = this.loaded();
    if (!stage || !music) return;
    const start = this.soon();
    this.clear(start, fadeS);
    this.current = new Ensemble(stage.hall, voices(music), start, at, fadeS);
    this.current.schedule(start + AHEAD_S);
    this.from = at;
    this.at.set(at);
    this.accompany();
  }

  /** The first moment something not yet built can sound. */
  private soon(): number {
    return (this.stage?.ctx.currentTime ?? 0) + LEAD_S;
  }

  /** Fade out everything that sounds, from context time `at`. */
  private clear(at: number, fadeS: number): void {
    this.last?.leave(at, fadeS);
    this.current?.leave(at, fadeS);
    this.encore?.leave(at, 0);
    this.last = null;
    this.current = null;
    this.encore = null;
  }

  private tick(): void {
    const { stage, current } = this;
    const music = this.loaded();
    if (!stage || !current || !music) return;
    // A phone stops it for a call, or as the microphone opens, and the clock with it.
    if (stage.ctx.state !== "running") void stage.ctx.resume();
    const now = stage.ctx.currentTime;
    const duration = durationOf(music);
    const end = current.origin + duration;

    this.last?.schedule(now + AHEAD_S);
    if (this.last?.over) this.last = null;
    current.schedule(now + AHEAD_S);
    if (!this.loops()) {
      // Put on already, and not wanted after all.
      this.encore?.leave(now, 0);
      this.encore = null;
    } else if (!this.encore && now > end - AHEAD_S) {
      this.encore = new Ensemble(stage.hall, voices(music), Math.max(end, now + LEAD_S), 0, 0);
    }
    this.encore?.schedule(now + AHEAD_S);
    if (now >= end) {
      if (this.encore) {
        this.last = current;
        this.current = this.encore;
        this.from = -1;
        this.encore = null;
      } else {
        this.at.set(duration);
        this.rest();
        return;
      }
    }
    this.at.set(this.now());
    this.accompany();
  }

  /** Have the recordings told along with the music while they can be heard. */
  private accompany(): void {
    const { stage } = this;
    const music = this.loaded();
    if (!stage || !music) return;
    const wanted = this.voice() > 0 && this.playing();
    const soon = this.soon();
    for (const sounding of [this.last, this.current, this.encore]) {
      sounding?.tell((plays) => {
        const mine = wanted ? music.find(({ part }) => part.plays === plays) : undefined;
        return mine ? stage.recordings.of(mine) : null;
      }, soon);
      if (wanted) sounding?.schedule(soon + AHEAD_S);
    }
  }

  private balance(voice: number): void {
    const { stage } = this;
    if (!stage) return;
    const now = stage.ctx.currentTime;
    // As loud in the middle as at either end.
    const angle = (voice * Math.PI) / 2;
    stage.music.gain.setTargetAtTime(Math.cos(angle), now, 0.03);
    stage.voice.gain.setTargetAtTime(Math.sin(angle), now, 0.03);
    this.accompany();
  }

  /** Everything between the pieces and the speaker, made at the first tap. */
  private open(): Promise<Stage> {
    const came = (): void => {
      this.accompany();
    };
    this.opening ??= openStage(this.api.roomUrl(), (take) => this.api.soundUrl(take), came).then(
      (stage) => {
        this.stage = stage;
        this.balance(this.voice());
        return stage;
      },
      (err: unknown) => {
        // So that another tap tries again.
        this.opening = null;
        throw err;
      },
    );
    return this.opening;
  }
}

interface Stage {
  readonly ctx: AudioContext;
  readonly hall: Hall;
  readonly music: GainNode;
  readonly voice: GainNode;
  readonly recordings: Recordings;
}

/** What each part of some music plays, and how loud. */
function voices(music: readonly Playing[]): Voice[] {
  return music.map(({ part, gain }) => ({ plays: part.plays, gain }));
}

async function openStage(roomUrl: string, soundUrl: (take: string) => string, came: () => void): Promise<Stage> {
  useAudioFor("playback");
  const ctx = new AudioContext({ sampleRate: SAMPLE_RATE, latencyHint: "balanced" });
  const music = new GainNode(ctx);
  music.connect(ctx.destination);
  const voice = new GainNode(ctx, { gain: 0 });
  voice.connect(ctx.destination);

  const response = await fetch(roomUrl);
  if (!response.ok) throw new Error(`the room answered ${response.status}`);
  const echoes = decodePcm(await response.arrayBuffer());
  return { ctx, hall: openHall(ctx, echoes, music, voice), music, voice, recordings: new Recordings(ctx, soundUrl, came) };
}
