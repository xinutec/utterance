import { describe, expect, it } from "vitest";

import { outline } from "./trim-dialog";

describe("the outline of a recording", () => {
  it("is as tall as it is loud, against its own loudest moment", () => {
    const samples = new Float32Array([0, 0.1, -0.5, 0.2, 0.25, 0]);
    expect(outline(samples, 3).map((bar) => Math.round(bar * 100))).toEqual([20, 100, 50]);
  });

  it("is flat for silence, and whole for less than a sample a bar", () => {
    expect(outline(new Float32Array(100), 4)).toEqual([0, 0, 0, 0]);
    expect(outline(new Float32Array([0.5, 0.5]), 4)).toHaveLength(4);
  });
});
