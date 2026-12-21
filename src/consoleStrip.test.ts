import { describe, expect, it } from "vitest";
import { sayingDay, sayingVersion } from "./consoleStrip";

describe("the strip of the dress grid", () => {
  it("says the version short", () => {
    expect(["1.0.0", "0.9.1", "1.10.0", "2.0.0-beta.1"].map(sayingVersion)).toEqual(["V1.0", "V0.9.1", "V1.10", "V2.0.0-beta.1"]);
  });

  it("says the day in the language's own order, a dash between its figures", () => {
    const day = new Date(2026, 11, 21);
    expect(["fr", "de", "ja", "en"].map((language) => sayingDay(day, language))).toEqual(["21-12-2026", "21-12-2026", "2026-12-21", "12-21-2026"]);
  });
});
