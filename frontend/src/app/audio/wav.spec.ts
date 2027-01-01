import { describe, expect, it } from "vitest";

import { concatBlocks, decodePcm, encodeWav, heardIn } from "./wav";

/** Read the encoded blob back as a DataView so the bytes can be asserted on. */
async function bytes(blob: Blob): Promise<DataView> {
  return new DataView(await blob.arrayBuffer());
}

const ascii = (view: DataView, offset: number, length: number): string =>
  Array.from({ length }, (_, i) => String.fromCharCode(view.getUint8(offset + i))).join("");

describe("encodeWav", () => {
  it("writes a header the backend decoder recognises", async () => {
    const view = await bytes(encodeWav(new Float32Array([0, 0.5, -0.5]), 48000));

    expect(ascii(view, 0, 4)).toBe("RIFF");
    expect(ascii(view, 8, 4)).toBe("WAVE");
    expect(ascii(view, 12, 4)).toBe("fmt ");
    expect(ascii(view, 36, 4)).toBe("data");
    expect(view.getUint16(20, true)).toBe(1); // uncompressed PCM
    expect(view.getUint16(22, true)).toBe(1); // mono
    expect(view.getUint32(24, true)).toBe(48000);
    expect(view.getUint16(34, true)).toBe(16); // bits per sample
  });

  it("declares sizes that match the payload", async () => {
    const view = await bytes(encodeWav(new Float32Array(100), 16000));

    // A wrong size here is the classic WAV bug: players and decoders either
    // truncate the audio or read past the end, and neither reports why.
    expect(view.getUint32(40, true)).toBe(200); // data chunk: 100 samples * 2 bytes
    expect(view.getUint32(4, true)).toBe(view.byteLength - 8);
    expect(view.byteLength).toBe(44 + 200);
  });

  it("derives byte rate and block align from the format", async () => {
    const view = await bytes(encodeWav(new Float32Array(10), 44100));

    expect(view.getUint32(28, true)).toBe(44100 * 2);
    expect(view.getUint16(32, true)).toBe(2);
  });

  it("round-trips sample values", async () => {
    const view = await bytes(encodeWav(new Float32Array([0, 1, -1, 0.5]), 16000));

    expect(view.getInt16(44, true)).toBe(0);
    expect(view.getInt16(46, true)).toBe(32767);
    expect(view.getInt16(48, true)).toBe(-32767);
    expect(view.getInt16(50, true)).toBe(Math.round(0.5 * 32767));
  });

  it("clamps out-of-range samples instead of wrapping them", async () => {
    // Wrapping would turn a clipped peak into a full-scale sample of the
    // opposite sign — an impulse the analyser would read as an onset.
    const view = await bytes(encodeWav(new Float32Array([2, -2]), 16000));

    expect(view.getInt16(44, true)).toBe(32767);
    expect(view.getInt16(46, true)).toBe(-32767);
  });

  it("encodes an empty recording without producing a malformed file", async () => {
    const view = await bytes(encodeWav(new Float32Array(0), 16000));

    expect(view.byteLength).toBe(44);
    expect(view.getUint32(40, true)).toBe(0);
  });
});

describe("decodePcm", () => {
  /** Two moments, a different level in each ear. */
  const file = (channels: number): ArrayBuffer => {
    const view = new DataView(new ArrayBuffer(52));
    view.setUint16(22, channels, true);
    view.setUint16(34, 16, true);
    [32767, 0, -32767, 16384].forEach((x, i) => {
      view.setInt16(44 + 2 * i, x, true);
    });
    return view.buffer;
  };

  it("gives each ear its own samples", () => {
    const [left, right] = decodePcm(file(2));
    expect([...(left ?? [])]).toEqual([1, -1]);
    expect(right?.[1]).toBeCloseTo(0.5, 3);
  });

  it("gives a recording in one channel whole", () => {
    const [only, other] = decodePcm(file(1));
    expect(only).toHaveLength(4);
    expect([only?.[0], only?.[2], other]).toEqual([1, -1, undefined]);
  });

  it("refuses what is not such a file, instead of playing it as noise", () => {
    expect(() => decodePcm(file(0))).toThrow();
    expect(() => decodePcm(new ArrayBuffer(12))).toThrow();
  });
});

describe("concatBlocks", () => {
  it("joins captured blocks in order", () => {
    const joined = concatBlocks([new Float32Array([1, 2]), new Float32Array([3]), new Float32Array([4, 5])]);

    expect(Array.from(joined)).toEqual([1, 2, 3, 4, 5]);
  });

  it("handles no blocks at all", () => {
    expect(concatBlocks([]).length).toBe(0);
  });
});

describe("heardIn", () => {
  const RATE = 1000;
  /** Seconds of a tone at each of these levels in turn. */
  const sound = (...levels: readonly number[]): Float32Array =>
    Float32Array.from({ length: levels.length * RATE }, (_, i) => (levels[Math.floor(i / RATE)] ?? 0) * Math.sin(i));

  it("leaves out the silence before and after, but for a breath of it", () => {
    const { from, to } = heardIn(sound(0, 0.001, 0.5, 0, 0.3, 0.001, 0), RATE);
    expect(from / RATE).toBeCloseTo(1.92, 1);
    expect(to / RATE).toBeCloseTo(5.08, 1);
  });

  it("goes by the loudest moment, so a soft voice is not silence", () => {
    const { from, to } = heardIn(sound(0.00001, 0.004, 0.00001), RATE);
    expect([from, to].map((at) => Math.round(at / RATE))).toEqual([1, 2]);
  });

  it("leaves a recording of nothing as it is", () => {
    expect(heardIn(sound(0, 0), RATE)).toEqual({ from: 0, to: 2 * RATE });
    expect(heardIn(new Float32Array(0), RATE)).toEqual({ from: 0, to: 0 });
  });
});
