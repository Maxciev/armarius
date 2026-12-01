import { describe, expect, it } from "vitest";
import { byReleaseDate, fmtReleaseDate, isRecent, releaseTime, sourceLabel } from "./releases";
import type { Volume } from "./types";

function volume(date: string | null, year: number | null = null): Volume {
  return { position: 1, title: "A Dream of Spring", date, year, url: null, status: "upcoming", ownedBookId: null, firstSeen: 0, extra: false, publisher: null, isbn: null };
}

describe("release dates", () => {
  it("reads real dates", () => {
    expect(releaseTime(volume("2011-07-12"))).toBe(Date.UTC(2011, 6, 12));
    expect(fmtReleaseDate(volume("2011-07-12"))).toContain("2011");
    expect(fmtReleaseDate(volume("2011-01-01"))).toBe("2011");
    expect(fmtReleaseDate(volume(null, 2027))).toBe("2027");
    expect(fmtReleaseDate(volume(null))).toBeNull();
    expect(isRecent(volume("2026-06-01"), Date.UTC(2026, 10, 23))).toBe(true);
    expect(isRecent(volume("2020-06-01"), Date.UTC(2026, 10, 23))).toBe(false);
  });

  it("never fails on what is not a date", () => {
    // Wikidata answers with an address for a book whose date is unknown
    for (const bad of ["http://www", "2011-13-45", "soon", ""]) {
      const v = volume(bad);
      expect(releaseTime(v)).toBeNull();
      expect(fmtReleaseDate(v)).toBeNull();
      expect(isRecent(v)).toBe(false);
      expect(fmtReleaseDate(volume(bad, 2027))).toBe("2027");
    }
    const list = [volume("http://www"), volume("2011-07-12"), volume(null, 2005)];
    expect(list.sort(byReleaseDate).map((v) => v.date ?? v.year)).toEqual([2005, "2011-07-12", "http://www"]);
  });
});

describe("sources", () => {
  it("names each source the watch asks", () => {
    expect(sourceLabel("hardcover")).toBe("Hardcover");
    expect(sourceLabel("isfdb")).toBe("ISFDB");
    expect(sourceLabel("wikidata")).toBe("Wikidata");
  });
});
