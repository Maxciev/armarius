import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { fieldRows, fmtPubdate, ownStart, ownTextOf, parseOwn, safeSummary, type Decision } from "./sorting";

const t = ((key: string, opts?: Record<string, unknown>) => (opts && "series" in opts ? `${opts.series} #${opts.index}` : key)) as unknown as TFunction;

function decision(over: Partial<Decision["proposed"]> = {}): Decision {
  const current = {
    title: "Mort [4]", authors: ["Terry Pratchett"], series: "Discworld", seriesIndex: 4, pubdate: "1988-02-01",
    commentsLen: 640, cover: null, formats: ["EPUB"], tags: ["Fantasy"], languages: ["eng"],
  };
  return {
    id: 1, path: "", current, tagsReplace: true, kind: null, wookieepedia: null, wookLinks: [],
    proposed: { title: "Mort", authors: ["Terry Pratchett"], series: "Discworld", seriesIndex: 4, pubdate: "1987-11-01", commentsHtml: null, tags: ["Fantasy"], languages: ["eng"], ...over },
    sources: { title: [{ code: "numberRemoved" }] }, flags: [], notes: [], covers: [], coverRecommended: null, titleQuestion: null,
  };
}

describe("sorting helpers", () => {
  it("keeps only bare formatting tags in summaries", () => {
    expect(safeSummary('<p>Hi <b>there</b></p><img src=x onerror="alert(1)"><p class="x">y</p><script>z</script>')).toBe("<p>Hi <b>there</b></p>y</p>z");
  });

  it("shows the year alone when only the year is known", () => {
    expect(fmtPubdate("1987-01-01")).toBe("1987");
    expect(fmtPubdate(null)).toBe("");
    // never an error for a value that is not a date
    expect(fmtPubdate("http://www")).toBe("http://www");
    expect(fmtPubdate("1987-13-40")).toBe("1987-13-40");
  });

  it("marks only the fields that change", () => {
    const rows = fieldRows(t, decision());
    const changed = rows.filter((r) => r.changed).map((r) => r.key);
    expect(changed).toEqual(["title", "pubdate"]);
    expect(rows.find((r) => r.key === "series")?.proposed).toBe("Discworld #4");
    expect(fieldRows(t, decision({ seriesIndex: 5 })).find((r) => r.key === "series")?.changed).toBe(true);
  });

  it("starts a typed value from the one picked, and reads it back", () => {
    const d = decision({ seriesIndex: 5 });
    expect(ownStart(d, "series", true)).toEqual({ text: "Discworld", index: "5" });
    expect(ownStart(d, "series", false)).toEqual({ text: "Discworld", index: "4" });
    expect(ownStart(d, "pubdate", true)).toEqual({ text: "1987-11" });
    // a typed series number, with a comma as in French
    const { own, errors } = parseOwn({ series: { text: " Discworld ", index: "6,5" }, authors: { text: "Terry Pratchett\n\nNeil Gaiman" }, tags: { text: "Fantasy, Humour," } });
    expect(errors).toEqual({});
    expect(own).toEqual({ series: { name: "Discworld", index: 6.5 }, authors: ["Terry Pratchett", "Neil Gaiman"], tags: ["Fantasy", "Humour"] });
    // what is kept is shown again as it was typed
    expect(ownTextOf(own).series).toEqual({ text: "Discworld", index: "6.5" });
    // no series at all
    expect(parseOwn({ series: { text: "", index: "3" } }).own.series).toEqual({ name: "", index: null });
  });

  it("says what a typed value lacks", () => {
    const { own, errors } = parseOwn({ title: { text: "  " }, series: { text: "Discworld", index: "six" }, pubdate: { text: "1987-13" }, tags: { text: "" } });
    expect(errors).toEqual({ title: "sort.ownRequired", series: "sort.ownBadNumber", pubdate: "sort.ownBadDate" });
    // an empty list of tags takes them all away
    expect(own).toEqual({ tags: [] });
    expect(parseOwn({ pubdate: { text: "1987" } }).own.pubdate).toBe("1987");
    expect(parseOwn({ pubdate: { text: "1987-11-12" } }).errors).toEqual({});
  });
});
