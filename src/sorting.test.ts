import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { changeSummary, fieldRows, fmtPubdate, isCertain, ownStart, ownTextOf, parseOwn, safeSummary, type Decision, type ReviewBatch } from "./sorting";

const t = ((key: string, opts?: Record<string, unknown>) => (opts && "series" in opts ? `${opts.series} #${opts.index}` : key)) as unknown as TFunction;

function decision(over: Partial<Decision["proposed"]> = {}, now: Partial<Decision["current"]> = {}): Decision {
  const current = {
    title: "Mort [4]",
    authors: ["Terry Pratchett"],
    series: "Discworld",
    seriesIndex: 4,
    pubdate: "1988-02-01",
    commentsLen: 640,
    cover: null,
    formats: ["EPUB"],
    tags: ["Fantasy"],
    languages: ["eng"],
    ...now,
  };
  return {
    id: 1,
    path: "",
    current,
    tagsReplace: true,
    kind: null,
    wookieepedia: null,
    wookLinks: [],
    proposed: { title: "Mort", authors: ["Terry Pratchett"], series: "Discworld", seriesIndex: 4, pubdate: "1987-11-01", commentsHtml: null, tags: ["Fantasy"], languages: ["eng"], ...over },
    sources: { title: [{ code: "numberRemoved" }] },
    flags: [],
    notes: [],
    covers: [],
    coverRecommended: null,
    titleQuestion: null,
  };
}

describe("sorting helpers", () => {
  it("keeps only bare formatting tags in summaries", () => {
    expect(safeSummary('<p>Hi <b>there</b></p><img src=x onerror="alert(1)"><p class="x">y</p><script>z</script>')).toBe("<p>Hi <b>there</b></p>y</p>z");
  });

  // (session 75b: `<br/>`, as a book's summary written as XHTML has it, was dropped, its two lines joined)
  it("keeps a line's end however it is written", () => {
    expect(safeSummary("One<br/>two<br />three<BR>four<br/ >five")).toBe("One<br/>two<br />three<BR>four<br/ >five");
    expect(safeSummary('One<br class="x"/>two<br onclick="x()">three')).toBe("Onetwothree");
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

  it("shows the tags a proposal adds and those it takes away, as they are written", () => {
    const tags = (d: Decision) => fieldRows(t, d).find((r) => r.key === "tags");
    // an assistant's list takes the place of the book's own; the sources' is added to it
    const whole = (own: string[], proposed: string[]): Decision => decision({ tags: proposed }, { tags: own });
    const more = (own: string[], proposed: string[]): Decision => ({ ...whole(own, proposed), tagsReplace: false });
    const [sf, wh] = ["Science Fiction", "Warhammer 40K"];
    expect(tags(whole(["Fantasy"], [sf, wh]))).toMatchObject({ current: "Fantasy", proposed: `${sf}, ${wh}`, changed: true, added: [sf, wh], removed: ["Fantasy"] });
    // a tag taken away and none added is a change too
    expect(tags(whole(["Graphic Novel", sf, wh], [sf, wh]))).toMatchObject({ proposed: `${sf}, ${wh}`, changed: true, added: [], removed: ["Graphic Novel"] });
    // a tag never replaced is in the list the engine gives: it is neither added nor taken away
    expect(tags(whole(["Fantasy", "Signed"], [sf, "Signed"]))).toMatchObject({ changed: true, added: [sf], removed: ["Fantasy"] });
    // a book without a tag; an empty list; the same tags in another order
    expect(tags(whole([], [sf]))).toMatchObject({ current: "", proposed: sf, changed: true, added: [sf], removed: [] });
    expect(tags(whole(["Fantasy"], []))).toMatchObject({ proposed: "", changed: true, added: [], removed: ["Fantasy"] });
    expect(tags(whole([sf, wh], [wh, sf]))).toMatchObject({ changed: false, added: [], removed: [] });
    // added to the book's own, a list takes none away, and one that adds none changes nothing
    expect(tags(more(["Fantasy"], [sf]))).toMatchObject({ proposed: `Fantasy, ${sf}`, changed: true, added: [sf], removed: [] });
    expect(tags(more(["Graphic Novel", sf, wh], [sf, wh]))).toMatchObject({ proposed: `Graphic Novel, ${sf}, ${wh}`, changed: false, added: [], removed: [] });
    // "My choice" starts from the list the proposal would leave
    expect(ownStart(more(["Fantasy"], [sf]), "tags", true)).toEqual({ text: `Fantasy, ${sf}` });
    expect(ownStart(whole(["Fantasy"], [sf]), "tags", true)).toEqual({ text: sf });
    expect(ownStart(whole(["Fantasy"], [sf]), "tags", false)).toEqual({ text: "Fantasy" });
  });

  it("shows a summary and an identifier said to be another book's, each on its line", () => {
    const row = (d: Decision, key: string) => fieldRows(t, d).find((r) => r.key === key);
    const said = (code: string) => ({ code, params: { reason: "It tells of another book." } });
    const gone = {
      ...decision({ summaryRemoved: true, identifiersRemoved: { isbn: "9780306406157", goodreads: "12" } }),
      sources: { comments: [said("assistant")], identifiers: [said("assistant")] },
    };
    // taken away, with nothing in its place
    expect(row(gone, "comments")).toMatchObject({ current: "sort.summaryLen", proposed: "", changed: true, reasons: ["It tells of another book."] });
    expect(row(gone, "identifiers")).toMatchObject({ current: "ISBN 9780306406157, Goodreads 12", proposed: "", changed: true, reasons: ["It tells of another book."] });
    expect(changeSummary(t, gone)).toContain("sort.fields.identifiers");
    // one of the sources' in its place
    expect(row(decision({ commentsHtml: "<p>The apprentice.</p>" }), "comments")).toMatchObject({ proposed: "sort.newSummary", changed: true });
    // nothing said of either: the summary is kept, and no line speaks of identifiers
    expect(row(decision(), "comments")).toMatchObject({ proposed: "sort.kept", changed: false });
    expect(row(decision(), "identifiers")).toBeUndefined();
    // typed in the place of one taken away, a summary starts from nothing
    expect(ownStart(gone, "comments", true, "<p>The whaler.</p>")).toEqual({ text: "" });
  });

  it("shows the cycle and its number like the series", () => {
    const cycle = (d: Decision) => fieldRows(t, d).find((r) => r.key === "cycle");
    // no cycle anywhere: the row is there all the same, to type one
    expect(cycle(decision())).toMatchObject({ current: "", proposed: "", changed: false });
    expect(fieldRows(t, decision()).map((r) => r.key)).toEqual(["title", "authors", "series", "cycle", "pubdate", "comments", "tags", "languages"]);
    // the book's own cycle is shown; a proposal without one leaves it alone
    expect(cycle(decision({}, { cycle: "Death", cycleIndex: 1 }))).toMatchObject({ current: "Death #1", changed: false });
    // a cycle the sources give, or another number for the book's own
    expect(cycle(decision({ cycle: "Death", cycleIndex: 1 }))).toMatchObject({ current: "", proposed: "Death #1", changed: true });
    expect(cycle(decision({ cycle: "Death", cycleIndex: 2 }, { cycle: "Death", cycleIndex: 1 }))).toMatchObject({ current: "Death #1", proposed: "Death #2", changed: true });
    expect(cycle(decision({ cycle: "Death" }, { cycle: "Death", cycleIndex: null }))?.changed).toBe(false);
    // a typed cycle starts from the value picked, and is read back with its number
    const d = decision({ cycle: "Death", cycleIndex: 2 }, { cycle: "Ankh-Morpork", cycleIndex: 7 });
    expect(ownStart(d, "cycle", true)).toEqual({ text: "Death", index: "2" });
    expect(ownStart(d, "cycle", false)).toEqual({ text: "Ankh-Morpork", index: "7" });
    expect(ownStart(decision(), "cycle", false)).toEqual({ text: "", index: "" });
    expect(parseOwn({ cycle: { text: " Death ", index: "1,5" } })).toEqual({ own: { cycle: { name: "Death", index: 1.5 } }, errors: {} });
    expect(parseOwn({ cycle: { text: "Death", index: "one" } }).errors).toEqual({ cycle: "sort.ownBadNumber" });
    // no cycle at all
    expect(parseOwn({ cycle: { text: "", index: "3" } }).own.cycle).toEqual({ name: "", index: null });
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

  it("types a summary and a language where the sources found none", () => {
    // a summary typed in paragraphs, kept as simple HTML
    expect(parseOwn({ comments: { text: "Death takes <an> apprentice.\n\nMort learns." } }).own.comments).toBe("<p>Death takes &lt;an&gt; apprentice.</p><p>Mort learns.</p>");
    expect(parseOwn({ comments: { text: "  " } }).errors).toEqual({ comments: "sort.ownRequired" });
    // the book's summary is not in the batch: a typed one starts from it once it was fetched
    expect(ownStart(decision(), "comments", false)).toEqual({ text: "" });
    // the main language is chosen; the book's other ones are kept after it
    const d = decision({ languages: [] }, { languages: ["eng", "fra"] });
    expect(ownStart(d, "languages", false)).toEqual({ text: "eng", others: ["fra"] });
    expect(ownStart(d, "languages", true)).toEqual({ text: "", others: [] });
    expect(parseOwn({ languages: { text: "fra", others: ["fra", "eng"] } }).own.languages).toEqual(["fra", "eng"]);
    expect(parseOwn({ languages: { text: "" } }).errors).toEqual({ languages: "sort.ownRequired" });
    expect(ownTextOf({ languages: ["deu", "eng"] }).languages).toEqual({ text: "deu", others: ["eng"] });
  });
});

describe("what counts as certain (session 51)", () => {
  const batchOf = (d: Decision, over: Partial<ReviewBatch> = {}): ReviewBatch => ({
    id: "b",
    name: "b",
    source: "app",
    openedAt: 0,
    batch: { minCoverHeight: 0, cycleColumn: null, books: [d] },
    choices: {},
    ...over,
  });
  const flagged = (...codes: string[]) => ({ ...decision(), flags: codes.map((code) => ({ code })) });

  it("is a book still to check, with no alert", () => {
    expect(isCertain(batchOf(decision()), decision())).toBe(true);
  });

  it("stays certain when an alert only says what the sources did not have", () => {
    const d = flagged("noSummary", "noBetterCover", "noHdBest", "noHdSmall", "noSummaryInLanguage", "wookCoversOnly", "wookHd");
    expect(isCertain(batchOf(d), d)).toBe(true);
  });

  it("is doubtful when an alert asks to check or to choose, or is one not known here", () => {
    for (const code of ["hcDateDiffers", "noGenre", "languageUnknown", "omnibus", "tagsUnsure", "hdScansOnly", "notInIsfdb", "isfdbNotRead", "noSourceKnows", "pagesRank", "aNewOne"]) {
      const d = flagged("noSummary", code);
      expect(isCertain(batchOf(d), d)).toBe(false);
    }
  });

  it("is doubtful while a question of its title is open", () => {
    const question = { reason: { code: "text" }, options: [], decided: false };
    const open = { ...decision(), titleQuestion: question };
    expect(isCertain(batchOf(open), open)).toBe(false);
    const decided = { ...decision(), titleQuestion: { ...question, decided: true } };
    expect(isCertain(batchOf(decided), decided)).toBe(true);
  });

  it("is not a book already decided, written, or no longer in the library", () => {
    const d = decision();
    for (const status of ["validated", "skipped", "applied"] as const) {
      expect(isCertain(batchOf(d, { choices: { "1": { status, refused: [], cover: null, title: null } } }), d)).toBe(false);
    }
    expect(isCertain(batchOf(d, { libraryIds: true, inLibrary: {} }), d)).toBe(false);
    expect(isCertain(batchOf(d, { libraryIds: true, inLibrary: { "1": 7 } }), d)).toBe(true);
  });
});
