import { describe, expect, it } from "vitest";
import { byReleaseDate, fmtReleaseDate, isRecent, releasesByList, releaseTime, sourceLabel } from "./releases";
import type { ReleaseStore, UnitResult, Volume } from "./types";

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

describe("lists", () => {
  const vol = (position: number, title: string, status: Volume["status"]): Volume => ({ ...volume(null), position, title, status });
  const unit = (series: string, sourceName: string, sourceUrl: string, volumes: Volume[]): UnitResult => ({
    key: `s:${series}`,
    series,
    cycle: null,
    status: "ok",
    source: "hardcover",
    sourceName,
    sourceUrl,
    error: null,
    checkedAt: 0,
    firstCheckedAt: 0,
    byCycle: false,
    volumes,
  });

  it("shows once a list the library files under two names", () => {
    const pern = "https://hardcover.app/series/dragonriders-of-pern-publication-order";
    const store: ReleaseStore = {
      lastRun: null,
      units: {
        "s:The Dragonriders of Pern": unit("The Dragonriders of Pern", "Dragonriders of Pern (Publication Order)", pern, [vol(1, "Dragonflight", "missing"), vol(24, "Dragon's Code", "owned")]),
        "s:Dragonriders of Pern": unit("Dragonriders of Pern", "Dragonriders of Pern (Publication Order)", pern, [vol(1, "Dragonflight", "owned"), vol(24, "Dragon's Code", "missing")]),
        "s:Pern": unit("Pern", "Harper Hall of Pern", "https://hardcover.app/series/harper-hall-of-pern", [vol(1, "Dragonsong", "owned")]),
      },
    };
    const lists = releasesByList(store);
    expect(lists.map((l) => l.names)).toEqual([["Dragonriders of Pern", "The Dragonriders of Pern"], ["Pern"]]);
    expect(lists[0].series).toBe("Dragonriders of Pern");
    // owned under either name: owned
    expect(lists[0].volumes.map((v) => v.volume.status)).toEqual(["owned", "owned"]);
  });
});
