import { describe, expect, it } from "vitest";

import { reading } from "./knob-row";

describe("reading", () => {
  it("says a value the way somebody would", () => {
    expect(reading(0.4, { unit: "%", step: 0.05 })).toBe("40%");
    expect(reading(-0.3, { unit: "%", step: 0.05 })).toBe("-30%");
    expect(reading(0.45, { unit: "×", step: 0.05 })).toBe("0.45×");
    expect(reading(2.5, { unit: "octaves", step: 0.25 })).toBe("2.5 octaves");
    expect(reading(7, { unit: "", step: 1 })).toBe("7");
  });

  it("does not show the dust of adding steps up", () => {
    expect(reading(0.15000000000000002, { unit: "s", step: 0.05 })).toBe("0.15 s");
    expect(reading(2.0000000000000004, { unit: "s", step: 0.1 })).toBe("2 s");
  });
});
