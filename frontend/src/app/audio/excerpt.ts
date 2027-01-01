import { SAMPLE_RATE } from "./performance";
import { useAudioFor } from "./session";

/** Plays a stretch of one recording, as it is. */
export class Excerpt {
  private heard: { readonly context: AudioContext; readonly sound: AudioBuffer } | null = null;
  /** Counts what was asked for: it may be stopped again before the sound could start. */
  private asked = 0;
  private playing: { readonly source: AudioBufferSourceNode; readonly from: number; readonly since: number } | null = null;

  constructor(private readonly samples: Float32Array<ArrayBuffer>) {}

  /** From one second to another, in place of what was playing; `ended` hears when it got there by itself. */
  async play(from: number, to: number, ended: () => void): Promise<void> {
    this.stop();
    const mine = this.asked;
    const { context, sound } = (this.heard ??= this.open());
    await context.resume();
    if (mine !== this.asked) return;
    const source = new AudioBufferSourceNode(context, { buffer: sound });
    source.connect(context.destination);
    source.onended = () => {
      if (this.playing?.source !== source) return;
      this.playing = null;
      ended();
    };
    this.playing = { source, from, since: context.currentTime };
    source.start(0, from, Math.max(0, to - from));
  }

  private open(): { context: AudioContext; sound: AudioBuffer } {
    useAudioFor("playback");
    const context = new AudioContext({ sampleRate: SAMPLE_RATE });
    const sound = context.createBuffer(1, this.samples.length, SAMPLE_RATE);
    sound.copyToChannel(this.samples, 0);
    return { context, sound };
  }

  /** Which second of the recording comes out of the speaker now, or nothing. */
  at(): number | null {
    const { heard, playing } = this;
    if (!heard || !playing) return null;
    const { currentTime, outputLatency, baseLatency } = heard.context;
    return playing.from + Math.max(0, currentTime - (outputLatency || baseLatency || 0) - playing.since);
  }

  stop(): void {
    this.asked += 1;
    const { playing } = this;
    this.playing = null;
    playing?.source.stop();
  }

  close(): void {
    this.stop();
    void this.heard?.context.close();
    this.heard = null;
  }
}
