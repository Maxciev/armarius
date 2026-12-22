import { describe, expect, it } from "vitest";
import { sayingClock, sayingDay, sayingVersion } from "./consoleStrip";

describe("the strip of the dress grid", () => {
  it("says the version short", () => {
    expect(["1.0.0", "0.9.1", "1.10.0", "2.0.0-beta.1"].map(sayingVersion)).toEqual(["V1.0", "V0.9.1", "V1.10", "V2.0.0-beta.1"]);
  });

  it("says the day in the language's own order, a dash between its figures", () => {
    const day = new Date(2026, 11, 21);
    expect(["fr", "de", "ja", "en"].map((language) => sayingDay(day, language))).toEqual(["21-12-2026", "21-12-2026", "2026-12-21", "12-21-2026"]);
  });

  it("says the day of the week and the time as the language writes them", () => {
    const day = new Date(2026, 11, 22, 14, 5);
    expect(sayingClock(day, "fr")).toBe("mardi 14:05");
    expect(sayingClock(day, "de")).toMatch(/^Dienstag,? 14:05$/);
    expect(sayingClock(day, "en")).toMatch(/^Tuesday 2:05\sPM$/);
    // (in figures every language of the window reads)
    expect(sayingClock(day, "ar")).toMatch(/2:05/);
  });
});
