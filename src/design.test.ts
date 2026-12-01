import { describe, expect, it } from "vitest";
import { DEFAULT_DESIGN, eveningActive, nextDensity, storedDesign } from "./design";

const at = (time: string) => new Date(`2026-12-01T${time}:00`);

describe("evening reading", () => {
  it("follows the hours chosen, across midnight", () => {
    const evening = { mode: "scheduled" as const, from: "21:00", to: "07:00" };
    expect(eveningActive(evening, at("20:59"))).toBe(false);
    expect(eveningActive(evening, at("21:00"))).toBe(true);
    expect(eveningActive(evening, at("23:30"))).toBe(true);
    expect(eveningActive(evening, at("03:00"))).toBe(true);
    expect(eveningActive(evening, at("07:00"))).toBe(false);
    expect(eveningActive(evening, at("12:00"))).toBe(false);
  });

  it("follows the hours chosen within one day", () => {
    const evening = { mode: "scheduled" as const, from: "18:30", to: "23:00" };
    expect(eveningActive(evening, at("18:29"))).toBe(false);
    expect(eveningActive(evening, at("18:30"))).toBe(true);
    expect(eveningActive(evening, at("23:00"))).toBe(false);
  });

  it("is always on, or never, when asked", () => {
    expect(eveningActive({ mode: "always", from: "21:00", to: "07:00" }, at("12:00"))).toBe(true);
    expect(eveningActive({ mode: "off", from: "21:00", to: "07:00" }, at("22:00"))).toBe(false);
    // the same hour twice is no span at all
    expect(eveningActive({ mode: "scheduled", from: "21:00", to: "21:00" }, at("21:00"))).toBe(false);
  });
});

describe("design kept on the device", () => {
  it("falls back to the defaults when nothing can be read", () => {
    expect(storedDesign()).toEqual(DEFAULT_DESIGN);
  });
});

describe("Ctrl and the wheel on the cover wall", () => {
  it("goes one size at a time, and stops at either end", () => {
    expect(nextDensity("medium", 1)).toBe("large");
    expect(nextDensity("medium", -1)).toBe("small");
    expect(nextDensity("xlarge", 1)).toBe("xlarge");
    expect(nextDensity("xsmall", -1)).toBe("xsmall");
  });
});
