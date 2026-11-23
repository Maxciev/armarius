import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { fieldRows, fmtPubdate, safeSummary, type Decision } from "./sorting";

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
});
