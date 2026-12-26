import { describe, expect, it } from "vitest";

import { sidesOf } from "./labels";
import type { Place } from "./sound-map";

/** Names of eight letters on a map of 300 by 300 pixels, with a margin of 26 round it. */
const sides = (...places: readonly Place[]): string[] =>
  sidesOf(places.map((at) => ({ name: "Eight ab", at })), { width: 300, height: 300 }, 26, "");

describe("sidesOf", () => {
  it("puts a name to the right of its place, where there is room", () => {
    expect(sides([0.3, 0.5])).toEqual(["right"]);
    expect(sides([0.95, 0.5])).toEqual(["left"]);
  });

  it("lays no name over a neighbour, nor so near that it might be the neighbour's", () => {
    expect(sides([0.4, 0.5], [0.55, 0.5])).toEqual(["left", "right"]);
    const [first, second] = sides([0.5, 0.5], [0.5, 0.42]);
    expect(first).not.toBe("below");
    expect(second).not.toBe("above");
    expect(first).not.toBe(second);
  });
});
