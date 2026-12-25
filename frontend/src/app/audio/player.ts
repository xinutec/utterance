import { Injectable, computed, effect, inject, signal } from "@angular/core";

import type { Piece } from "../models";
import { RecordingsApi } from "../recordings-api";
import { type Hall, Performance, SAMPLE_RATE, openHall } from "./performance";
import { decodeStereo } from "./wav";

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

/** How far the recording may slip from the piece before it is put back. */
const SLIP_S = 0.12;

/** What is played: a piece, and the recording it was made from. */
interface Loaded {
  readonly piece: Piece;
  readonly recordingId: string;
}

/**
 * Plays a piece, live: one can be put in place of another without a pause, at the
 * same moment of the music, which is what makes a slider something to play with.
 *
 * Root-provided because a page has one pair of speakers. Whoever loads a piece
 * closes the player when they leave.
 */
@Injectable({ providedIn: "root" })
export class Player {
  private readonly api = inject(RecordingsApi);

  readonly playing = signal(false);
  /** Seconds into the piece, a few times a second. A picture asks `now()` instead. */
  readonly at = signal(0);
  readonly loops = signal(true);
  /** From the music alone at 0 to the recording alone at 1. */
  readonly voice = signal(0);
  /** Why nothing sounds, when it should. */
  readonly trouble = signal<string | null>(null);

  private readonly loaded = signal<Loaded | null>(null);
  readonly durationS = computed(() => this.loaded()?.piece.arrangement.durationS ?? 0);

  private stage: Stage | null = null;
  private opening: Promise<Stage> | null = null;
  private current: Performance | null = null;
  /** Where in the piece the current performance took over; -1 for an encore, which follows on from the end. */
  private from = 0;
  /** The same piece again, already put on for when this one ends. */
  private encore: Performance | null = null;
  private timer: ReturnType<typeof setInterval> | null = null;
  private silence: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    effect(() => {
      this.balance(this.voice(), this.loaded()?.piece.voiceGain ?? 1);
    });
  }

  /**
   * Play this piece from now on, from the same place: the same share of the way
   * through, since another pace is another length.
   */
  load(piece: Piece, recordingId: string): void {
    const before = this.durationS();
    // Where the old one will have got to when the new one takes over.
    const reached = this.playing() ? this.current?.position(this.soon()) : this.at();
    const share = before > 0 ? ((reached ?? 0) / before) % 1 : 0;
    this.loaded.set({ piece, recordingId });
    const at = Math.max(share, 0) * piece.arrangement.durationS;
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
    stage.recording.pause();
    this.silence = setTimeout(() => {
      void stage.ctx.suspend();
    }, TAIL_S * 1000);
  }

  /** Have the piece sound from `at`, over whatever sounds now. */
  private perform(at: number, fadeS: number): void {
    const { stage } = this;
    const loaded = this.loaded();
    if (!stage || !loaded) return;
    const start = this.soon();
    this.clear(start, fadeS);
    this.current = new Performance(stage.hall, loaded.piece.arrangement, start, at, fadeS);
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
    this.current?.leave(at, fadeS);
    this.encore?.leave(at, 0);
    this.current = null;
    this.encore = null;
  }

  private tick(): void {
    const { stage, current } = this;
    const loaded = this.loaded();
    if (!stage || !current || !loaded) return;
    const now = stage.ctx.currentTime;
    const { arrangement } = loaded.piece;
    const end = current.origin + arrangement.durationS;

    current.schedule(now + AHEAD_S);
    if (!this.loops()) {
      // Put on already, and not wanted after all.
      this.encore?.leave(now, 0);
      this.encore = null;
    } else if (!this.encore && now > end - AHEAD_S) {
      this.encore = new Performance(stage.hall, arrangement, Math.max(end, now + LEAD_S), 0, 0);
    }
    this.encore?.schedule(now + AHEAD_S);
    if (now >= end) {
      if (this.encore) {
        this.current = this.encore;
        this.from = -1;
        this.encore = null;
      } else {
        this.at.set(arrangement.durationS);
        this.rest();
        return;
      }
    }
    this.at.set(this.now());
    this.accompany();
  }

  /**
   * Keep the recording at the same moment as the piece while it can be heard. At
   * another pace it is stretched, not transposed: browsers keep a voice's pitch.
   */
  private accompany(): void {
    const { stage } = this;
    const loaded = this.loaded();
    if (!stage || !loaded) return;
    const { recording } = stage;
    if (this.voice() === 0 || !this.playing()) {
      recording.pause();
      return;
    }
    const url = this.api.audioUrl(loaded.recordingId);
    if (!recording.src.endsWith(url)) recording.src = url;
    const length = recording.duration;
    // Unknown until its header has arrived; the next tick will know.
    const pace = Number.isFinite(length) ? length / loaded.piece.arrangement.durationS : 1;
    // Beyond this a browser refuses, and nobody would call it a voice.
    recording.playbackRate = Math.min(4, Math.max(0.25, pace));
    const at = this.now() * pace;
    if (Math.abs(recording.currentTime - at) > SLIP_S) recording.currentTime = at;
    if (recording.paused) {
      // dev-lint: allow-ignored-error it plays on the next tick, or the music goes on without it
      recording.play().catch(() => {});
    }
  }

  private balance(voice: number, voiceGain: number): void {
    const { stage } = this;
    if (!stage) return;
    const now = stage.ctx.currentTime;
    // As loud in the middle as at either end.
    const angle = (voice * Math.PI) / 2;
    stage.music.gain.setTargetAtTime(Math.cos(angle), now, 0.03);
    stage.voice.gain.setTargetAtTime(Math.sin(angle) * voiceGain, now, 0.03);
    this.accompany();
  }

  /** Everything between the pieces and the speaker, made at the first tap. */
  private open(): Promise<Stage> {
    this.opening ??= openStage(this.api.roomUrl()).then(
      (stage) => {
        this.stage = stage;
        this.balance(this.voice(), this.loaded()?.piece.voiceGain ?? 1);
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
  readonly recording: HTMLAudioElement;
}

async function openStage(roomUrl: string): Promise<Stage> {
  playThroughTheSilentSwitch();
  const ctx = new AudioContext({ sampleRate: SAMPLE_RATE, latencyHint: "balanced" });
  const music = new GainNode(ctx);
  music.connect(ctx.destination);
  const voice = new GainNode(ctx, { gain: 0 });
  voice.connect(ctx.destination);
  const recording = new Audio();
  recording.preload = "auto";
  recording.preservesPitch = true;
  ctx.createMediaElementSource(recording).connect(voice);

  const response = await fetch(roomUrl);
  if (!response.ok) throw new Error(`the room answered ${response.status}`);
  const echoes = decodeStereo(await response.arrayBuffer());
  return { ctx, hall: openHall(ctx, echoes, music), music, voice, recording };
}

/**
 * An iPhone mutes a page's sound with its ring switch unless the page says it is
 * there to play something.
 */
function playThroughTheSilentSwitch(): void {
  const session: unknown = Reflect.get(navigator, "audioSession");
  if (typeof session === "object" && session !== null) Reflect.set(session, "type", "playback");
}
