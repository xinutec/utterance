import { encodeWav } from "./wav";

/** A file the backend reads as it is. */
const WAV = /\.wav$/i;

/**
 * Any audio file as the WAV the backend takes: untouched if it is one, or decoded
 * here, by the same code that would play it. Rejects a file that is not audio.
 *
 * At 48 kHz, which is what phones record at: a browser decodes to a rate it is told
 * and does not say which the file had.
 */
export async function asWav(file: File): Promise<Blob> {
  if (WAV.test(file.name)) return file;
  const context = new OfflineAudioContext(1, 1, 48_000);
  const audio = await context.decodeAudioData(await file.arrayBuffer());
  const channels = Array.from({ length: audio.numberOfChannels }, (_, c) => audio.getChannelData(c));
  const mono = new Float32Array(audio.length);
  for (const channel of channels) {
    for (const [i, x] of channel.entries()) mono[i] = (mono[i] ?? 0) + x / channels.length;
  }
  return encodeWav(mono, audio.sampleRate);
}

/** A file's name without what says which kind of file it is. */
export function bareName(file: File): string {
  return file.name.replace(/\.[a-z0-9]{2,5}$/i, "");
}
