import { Injectable, computed, signal } from "@angular/core";

import { useAudioFor } from "./session";
import { concatBlocks, encodeWav, heardIn } from "./wav";

/** A finished take, ready to upload. */
export interface Take {
  readonly wav: Blob;
  readonly durationS: number;
  /** When it began, in seconds by the clock of the page (`performance.now()`). */
  readonly beganS: number;
}

/**
 * Seconds a sound is on its way from a microphone until the page has it. No browser says. With
 * the music itself as the singer it was 0.013 in Chromium and 0.043 in WebKit, and a real
 * microphone has a few thousandths of its own.
 */
const ARRIVES_S = 0.03;

/** How much of the recent level is kept to draw, and how much sound is in a bar of it. */
const BARS = 96;
const BAR_S = 0.05;

/** One capture under way, and everything to let go of when it ends. */
interface Capture {
  readonly stream: MediaStream;
  readonly context: AudioContext;
  readonly node: AudioWorkletNode;
  readonly blocks: Float32Array[];
}

/**
 * Microphone capture straight to WAV.
 *
 * Every piece of browser audio "help" is switched off on purpose. Echo
 * cancellation, noise suppression and automatic gain control all work by
 * modifying the spectrum and the level over time — which is the entire content
 * of a voiceprint. AGC alone would flatten the energy envelope that phrasing is
 * read from, and noise suppression eats the unvoiced consonants.
 */
@Injectable({ providedIn: "root" })
export class Recorder {
  private readonly capture = signal<Capture | null>(null);
  /** Whether a capture is running. */
  readonly recording = computed(() => this.capture() !== null);
  /** Seconds captured so far, updated as blocks arrive. */
  readonly elapsedS = signal(0);
  /** How loud the last few seconds were, 0..1 a bar, oldest first: proof that the microphone hears. */
  readonly levels = signal<readonly number[]>([]);

  /** The capture being opened, so that a second tap joins it and does not open another. */
  private opening: Promise<void> | null = null;
  private bar = { peak: 0, samples: 0 };
  /** When what is captured began to arrive. No block comes early, so the earliest to say so is right. */
  private beganS = Infinity;

  /** Whether this browser can capture at all — false over plain HTTP. */
  static get supported(): boolean {
    return typeof AudioWorkletNode !== "undefined" && navigator.mediaDevices !== undefined;
  }

  async start(): Promise<void> {
    if (this.recording()) return;
    this.opening ??= this.open().finally(() => {
      this.opening = null;
    });
    await this.opening;
  }

  /** Stop capturing and return the take, or `null` if nothing was recorded. */
  async stop(): Promise<Take | null> {
    const capture = this.capture();
    if (!capture) return null;
    const { sampleRate } = capture.context;
    await this.close();

    const all = concatBlocks(capture.blocks);
    if (all.length === 0) return null;
    const { from, to } = heardIn(all, sampleRate);
    const samples = all.subarray(from, to);
    // Clipping is not judged here. It is a property of the audio, so the
    // analyser measures it once for every take however it arrived — recorded
    // in this browser or uploaded as a file — and the UI reads that one answer.
    return {
      wav: encodeWav(samples, sampleRate),
      durationS: samples.length / sampleRate,
      beganS: this.beganS - ARRIVES_S + from / sampleRate,
    };
  }

  /** Abandon a capture without producing a take. */
  async cancel(): Promise<void> {
    await this.close();
  }

  private async open(): Promise<void> {
    useAudioFor("play-and-record");
    const stream = await navigator.mediaDevices
      .getUserMedia({
        audio: {
          channelCount: 1,
          echoCancellation: false,
          noiseSuppression: false,
          autoGainControl: false,
        },
      })
      .catch((err: unknown) => {
        useAudioFor("playback");
        throw err;
      });
    // No sampleRate constraint: let the device run natively and record whatever
    // it gives us. Asking the browser to convert adds a resampler we did not
    // write and cannot inspect, and the backend normalises the rate anyway.
    const context = new AudioContext();
    try {
      await context.audioWorklet.addModule("capture-worklet.js");
      const node = new AudioWorkletNode(context, "capture-processor");
      const blocks: Float32Array[] = [];
      node.port.onmessage = (event: MessageEvent<Float32Array>) => {
        blocks.push(event.data);
        this.meter(event.data, context.sampleRate);
      };
      context.createMediaStreamSource(stream).connect(node);
      // Worklets only pull input while connected to a destination. Nothing is
      // played: the processor returns no output, so the destination stays silent
      // and the microphone is never echoed back into the room.
      node.connect(context.destination);

      this.elapsedS.set(0);
      this.beganS = Infinity;
      this.levels.set([]);
      this.bar = { peak: 0, samples: 0 };
      this.capture.set({ stream, context, node, blocks });
    } catch (err) {
      // Or the microphone stays open, with its light on and nobody listening.
      release(stream);
      await context.close();
      throw err;
    }
  }

  private meter(block: Float32Array, sampleRate: number): void {
    this.elapsedS.update((s) => s + block.length / sampleRate);
    this.beganS = Math.min(this.beganS, performance.now() / 1000 - this.elapsedS());
    for (const sample of block) this.bar.peak = Math.max(this.bar.peak, Math.abs(sample));
    this.bar.samples += block.length;
    if (this.bar.samples < BAR_S * sampleRate) return;
    const { peak } = this.bar;
    this.levels.update((all) => [...all.slice(1 - BARS), peak]);
    this.bar = { peak: 0, samples: 0 };
  }

  private async close(): Promise<void> {
    const capture = this.capture();
    if (!capture) return;
    // Gone first: a tap while the device lets go must find nothing to stop twice.
    this.capture.set(null);
    capture.node.port.onmessage = null;
    capture.node.disconnect();
    release(capture.stream);
    await capture.context.close();
    useAudioFor("playback");
  }
}

/** Let go of a microphone. */
function release(stream: MediaStream): void {
  for (const track of stream.getTracks()) track.stop();
}
