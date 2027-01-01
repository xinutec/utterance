import { SAMPLE_RATE } from "./performance";
import { useAudioFor } from "./session";

/** Plays a stretch of one recording, as it is. */
export class Excerpt {
  private context: AudioContext | null = null;
  private playing: { readonly source: AudioBufferSourceNode; readonly from: number; readonly since: number } | null = null;

  constructor(private readonly samples: Float32Array<ArrayBuffer>) {}

  /** From one second to another, in place of what was playing; `ended` hears when it got there by itself. */
  async play(from: number, to: number, ended: () => void): Promise<void> {
    this.stop();
    useAudioFor("playback");
    const context = (this.context ??= new AudioContext({ sampleRate: SAMPLE_RATE }));
    await context.resume();
    const sound = context.createBuffer(1, this.samples.length, SAMPLE_RATE);
    sound.copyToChannel(this.samples, 0);
    const source = new AudioBufferSourceNode(context, { buffer: sound });
    source.connect(context.destination);
    source.onended = () => {
      if (this.playing?.source !== source) return;
      this.playing = null;
      ended();
    };
    this.stop();
    this.playing = { source, from, since: context.currentTime };
    source.start(0, from, Math.max(0, to - from));
  }

  /** Which second of the recording is heard now, or nothing. */
  at(): number | null {
    return this.playing && this.context
      ? this.playing.from + this.context.currentTime - this.playing.since
      : null;
  }

  stop(): void {
    const { playing } = this;
    this.playing = null;
    playing?.source.stop();
  }

  close(): void {
    this.stop();
    void this.context?.close();
    this.context = null;
  }
}
