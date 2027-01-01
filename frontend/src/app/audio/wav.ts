/**
 * Minimal WAV writing, so captured audio reaches the backend losslessly, and reading of
 * the one the backend sends.
 *
 * The backend's analyser takes WAV and nothing else — a deliberately narrow door
 * (see `utterance-analysis/src/wav.rs`). This is the other side of it.
 */

/** Bytes in the canonical WAV header this writer emits. */
const HEADER_BYTES = 44;

/** Full-scale value for signed 16-bit PCM. */
const INT16_MAX = 32767;

/**
 * Encode mono float samples as a 16-bit PCM WAV file.
 *
 * 16-bit rather than 32-bit float: it halves the upload, and the quantisation
 * floor sits around -96 dBFS, far below the noise floor of any microphone in a
 * room. Samples are clamped, not scaled to fit — normalising here would make the
 * energy envelope depend on the take's loudest moment.
 */
export function encodeWav(samples: Float32Array, sampleRate: number): Blob {
  const buffer = new ArrayBuffer(HEADER_BYTES + samples.length * 2);
  const view = new DataView(buffer);

  const ascii = (offset: number, text: string): void => {
    for (let i = 0; i < text.length; i++) view.setUint8(offset + i, text.charCodeAt(i));
  };

  const dataBytes = samples.length * 2;
  ascii(0, "RIFF");
  view.setUint32(4, 36 + dataBytes, true); // size of everything after this field
  ascii(8, "WAVE");
  ascii(12, "fmt ");
  view.setUint32(16, 16, true); // fmt chunk size
  view.setUint16(20, 1, true); // format 1 = uncompressed PCM
  view.setUint16(22, 1, true); // channels
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true); // byte rate: rate * channels * bytes
  view.setUint16(32, 2, true); // block align: channels * bytes per sample
  view.setUint16(34, 16, true); // bits per sample
  ascii(36, "data");
  view.setUint32(40, dataBytes, true);

  for (const [i, sample] of samples.entries()) {
    const clamped = Math.max(-1, Math.min(1, sample));
    view.setInt16(HEADER_BYTES + i * 2, Math.round(clamped * INT16_MAX), true);
  }

  return new Blob([buffer], { type: "audio/wav" });
}

/**
 * Every channel of a file as the backend writes its own (`utterance-realisation/src/wav.rs`).
 * By hand, since a browser's decoder is a process of its own that may not come up, and
 * then never answers.
 */
export function decodePcm(file: ArrayBuffer): Float32Array<ArrayBuffer>[] {
  const view = new DataView(file);
  const channels = file.byteLength < HEADER_BYTES ? 0 : view.getUint16(22, true);
  if (channels < 1 || view.getUint16(34, true) !== 16) throw new Error("not a file of sixteen bits");
  const frames = Math.floor((file.byteLength - HEADER_BYTES) / (2 * channels));
  return Array.from({ length: channels }, (_, channel) => {
    const samples = new Float32Array(frames);
    for (let i = 0; i < frames; i++) {
      samples[i] = view.getInt16(HEADER_BYTES + 2 * (channels * i + channel), true) / INT16_MAX;
    }
    return samples;
  });
}

/** Concatenate the captured blocks into one contiguous buffer. */
export function concatBlocks(blocks: readonly Float32Array[]): Float32Array {
  const total = blocks.reduce((n, b) => n + b.length, 0);
  const out = new Float32Array(total);
  let at = 0;
  for (const block of blocks) {
    out.set(block, at);
    at += block.length;
  }
  return out;
}

/**
 * What is quieter than this against the loudest moment is not singing, as an amplitude: 40 dB
 * down. Most rooms are louder than that, and then nothing is left out: what is cut here is
 * gone for good. Where the voice is, the backend finds out by its pitch.
 */
const QUIET = 0.01;

/** Seconds a level is taken over, and seconds left around what is heard. */
const LEVEL_S = 0.02;
const AROUND_S = 0.08;

/**
 * The part of a recording there is something in, as its first and last sample: before and
 * after it is a hand on its way to a button.
 */
export function heardIn(samples: Float32Array, sampleRate: number): { from: number; to: number } {
  const size = Math.max(1, Math.round(LEVEL_S * sampleRate));
  const levels = Array.from({ length: Math.ceil(samples.length / size) }, (_, i) => {
    const window = samples.subarray(i * size, (i + 1) * size);
    return Math.sqrt(window.reduce((sum, x) => sum + x * x, 0) / window.length);
  });
  const least = QUIET * levels.reduce((most, level) => Math.max(most, level), 0);
  const heard = (level: number): boolean => level > least;
  const [first, last] = [levels.findIndex(heard), levels.length - 1 - [...levels].reverse().findIndex(heard)];
  if (first < 0) return { from: 0, to: samples.length };
  const around = Math.round(AROUND_S * sampleRate);
  return {
    from: Math.max(0, first * size - around),
    to: Math.min(samples.length, (last + 1) * size + around),
  };
}
