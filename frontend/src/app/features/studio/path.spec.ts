import { describe, expect, it } from "vitest";

import { type Path, placeAt, readPath, simplified, writePath } from "./path";

describe("a path", () => {
  const path: Path = [
    { when: 0.2, place: [0, 1] },
    { when: 0.6, place: [1, 0.5] },
  ];

  it("goes straight from stop to stop, and waits at both ends", () => {
    expect(placeAt(path, 0)).toEqual([0, 1]);
    const [right, up] = placeAt(path, 0.3);
    expect(right).toBeCloseTo(0.25);
    expect(up).toBeCloseTo(0.875);
    expect(placeAt(path, 1)).toEqual([1, 0.5]);
  });

  it("reads back what it wrote", () => {
    expect(writePath(path)).toBe("200.0.1000_600.1000.500");
    expect(readPath(writePath(path))).toEqual(path);
  });

  it("is none where nobody wrote one", () => {
    const nonsense = [null, "", "_", "0.1", "0.1.1001", "0.-1.5", "500.1.1_400.1.1", Array(201).fill("0.1.1").join("_")];
    for (const written of nonsense) expect(readPath(written)).toBeNull();
  });

  it("needs few stops for a straight line, and all its corners", () => {
    const line = Array.from({ length: 101 }, (_, i) => ({ when: i / 100, place: [i / 100, 0.5] as const }));
    expect(simplified(line)).toHaveLength(2);
    const corner = line.map(({ when }) => ({ when, place: [Math.min(1, 2 * when), Math.max(0, 2 * when - 1)] as const }));
    expect(simplified(corner).map(({ when }) => when)).toEqual([0, 0.5, 1]);
  });

  it("stays near the finger, with no more stops than the backend takes", () => {
    const scribble = Array.from({ length: 3000 }, (_, i) => ({
      when: i / 2999,
      place: [0.5 + 0.5 * Math.sin(i / 9), 0.5 + 0.5 * Math.cos(i / 31)] as const,
    }));
    expect(simplified(scribble).length).toBeLessThanOrEqual(200);
    const calm = scribble.map((stop, i) => ({ ...stop, place: [0.5 + 0.4 * Math.sin(i / 400), 0.5] as const }));
    const few = simplified(calm);
    expect(few.length).toBeLessThan(60);
    for (const { when, place } of calm) expect(Math.abs(placeAt(few, when)[0] - place[0])).toBeLessThan(0.0121);
  });
});
