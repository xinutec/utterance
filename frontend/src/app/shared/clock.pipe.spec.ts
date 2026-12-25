import { describe, expect, it } from "vitest";

import { Clock } from "./clock.pipe";

describe("clock", () => {
  it("reads as a clock does", () => {
    const clock = new Clock();
    expect([0, 7.9, 60, 67, 754].map((s) => clock.transform(s))).toEqual(["0:00", "0:07", "1:00", "1:07", "12:34"]);
    expect(clock.transform(-0.2)).toBe("0:00");
  });
});
