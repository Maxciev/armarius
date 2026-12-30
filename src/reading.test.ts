import { describe, expect, it } from "vitest";
import type { Book } from "./types";
import { DEFAULT_LOOK, FONTS, FONT_FACES, fontsFor, lookKept, lookUnder, readLook, readMemory, readableFormat, readableFormats, readingFileName, readingKey } from "./reading";
import { fontFaces, pageStyles } from "./readingPage";
import zhHans from "./locales/zh-Hans.json";

const book = (formats: string[], uuid: string | null = "u-1"): Book => ({
  id: 7,
  title: "Mort",
  sort: "Mort",
  authors: ["Terry Pratchett"],
  authorSort: "Pratchett, Terry",
  series: null,
  seriesIndex: 1,
  customSeries: [],
  tags: [],
  languages: [],
  formats,
  pubdate: null,
  added: null,
  rating: null,
  hasCover: false,
  hasComments: false,
  path: "Terry Pratchett/Mort",
  uuid,
});

describe("what can be read here", () => {
  it("prefers the most comfortable format the book has", () => {
    expect(readableFormat(book(["MOBI", "EPUB"]))).toBe("EPUB");
    expect(readableFormat(book(["mobi", "PDF"]))).toBe("MOBI");
    expect(readableFormat(book(["AZW3"]))).toBe("AZW3");
    expect(readableFormat(book(["CBZ"]))).toBe("CBZ");
    expect(readableFormat(book(["PDF"]))).toBe("PDF");
    // a comic's own file before its PDF, and its CBZ before its CBR, which takes longer to open
    expect(readableFormat(book(["CBR"]))).toBe("CBR");
    expect(readableFormat(book(["pdf", "CBR"]))).toBe("CBR");
    expect(readableFormat(book(["cbr", "CBZ"]))).toBe("CBZ");
  });

  it("offers nothing for formats the reader does not show", () => {
    expect(readableFormat(book(["DJVU", "LIT"]))).toBeNull();
    expect(readableFormat(book([]))).toBeNull();
  });

  it("goes back to the format the book was begun in, while the book still has it", () => {
    expect(readableFormat(book(["EPUB", "MOBI"]), "MOBI")).toBe("MOBI");
    expect(readableFormat(book(["EPUB"]), "MOBI")).toBe("EPUB");
    // (a PDF begun as such is read on as a PDF: its pages are not those of the EPUB)
    expect(readableFormat(book(["EPUB", "PDF"]), "PDF")).toBe("PDF");
    expect(readableFormat(book(["EPUB", "PDF"]))).toBe("EPUB");
  });

  it("lists the files of a book the reader shows, the most comfortable first, for the choice on its page", () => {
    expect(readableFormats(book(["pdf", "DJVU", "EPUB"]))).toEqual(["EPUB", "PDF"]);
    expect(readableFormats(book(["MOBI"]))).toEqual(["MOBI"]);
    expect(readableFormats(book(["LIT"]))).toEqual([]);
  });

  it("names the file so that the engine recognises its format", () => {
    expect(readingFileName("EPUB")).toBe("book.epub");
    expect(readingFileName("KEPUB")).toBe("book.kepub.epub");
    expect(readingFileName("CBZ")).toBe("book.cbz");
    // (a CBR is given to the engine as the zip of its pictures)
    expect(readingFileName("CBR")).toBe("book.cbz");
    expect(readingFileName("FB2")).toBe("book.fb2");
    expect(readingFileName("PDF")).toBe("book.pdf");
    expect(readingFileName("AZW")).toBe("book.mobi");
  });

  it("remembers a book by its card, whatever its number in the index", () => {
    expect(readingKey(book(["EPUB"]))).toBe("u-1");
    expect(readingKey(book(["EPUB"], null))).toBe("id:7");
  });
});

describe("what is remembered from one opening to the next", () => {
  it("starts with nothing open and the usual look", () => {
    for (const nothing of [null, undefined, "x", 3, {}]) {
      expect(readMemory(nothing)).toEqual({ tabs: [], active: null, places: {}, look: DEFAULT_LOOK, books: {} });
    }
  });

  it("keeps tabs, the tab shown and the places", () => {
    const memory = readMemory({
      tabs: ["a", "b", "a", 5, ""],
      active: "b",
      places: { a: { format: "EPUB", cfi: "epubcfi(/6/4!/4)", fraction: 0.42, at: "2026-11-26T08:00:00Z" }, b: { fraction: 7 }, c: { fraction: "half" }, d: null },
      look: { paper: "night", size: 134, font: "sans", pages: 2, numbers: "nonsense" },
    });
    expect(memory.tabs).toEqual(["a", "b"]);
    expect(memory.active).toBe("b");
    expect(memory.places.a).toEqual({ format: "EPUB", cfi: "epubcfi(/6/4!/4)", fraction: 0.42, at: "2026-11-26T08:00:00Z" });
    expect(memory.places.b.fraction).toBe(1);
    expect(Object.keys(memory.places)).toEqual(["a", "b"]);
    // (a choice made before the seven typefaces: the plain one is now Atkinson Hyperlegible)
    expect(memory.look).toEqual({ paper: "night", size: 130, font: "atkinson", justify: true, flow: "pages", pages: 2, numbers: "book", margins: "usual", spacing: "usual" });
  });

  it("shows the library when the tab shown is no longer open", () => {
    expect(readMemory({ tabs: ["a"], active: "gone" }).active).toBeNull();
  });

  it("brings an odd look back to something readable", () => {
    expect(readLook({ paper: "pink", size: 9000, font: "comic", pages: 3 })).toEqual({
      paper: "eink",
      size: 220,
      font: "book",
      justify: true,
      flow: "pages",
      pages: 1,
      numbers: "book",
      margins: "usual",
      spacing: "usual",
    });
    expect(readLook({ margins: "wide", spacing: "loose" })).toMatchObject({ margins: "wide", spacing: "loose" });
    expect(readLook({ margins: "huge", spacing: 2 })).toMatchObject({ margins: "usual", spacing: "usual" });
    expect(readLook({ numbers: "chapter" }).numbers).toBe("chapter");
    expect(readLook({ size: 1 }).size).toBe(70);
    expect(readLook({ size: Number.NaN }).size).toBe(DEFAULT_LOOK.size);
    expect(readLook({ themePaper: "cream" }).themePaper).toBe("cream");
    expect(readLook({ themePaper: "pink" })).not.toHaveProperty("themePaper");
  });

  it("reads on the paper a theme brings until another is chosen, and keeps the other themes' own", () => {
    const cream = { ...DEFAULT_LOOK, paper: "cream" as const };
    expect(lookUnder(cream).paper).toBe("cream");
    expect(lookUnder(cream, "night").paper).toBe("night");
    // another setting changed there chooses no paper
    const larger = lookKept(cream, { ...lookUnder(cream, "night"), size: 150 }, "night");
    expect(larger).toEqual({ ...cream, size: 150 });
    // a paper chosen there is kept for there alone
    const chosen = lookKept(larger, { ...lookUnder(larger, "night"), paper: "eink" }, "night");
    expect(lookUnder(chosen, "night").paper).toBe("eink");
    expect(lookUnder(chosen).paper).toBe("cream");
    // and under the other themes, theirs changes alone
    expect(lookUnder(lookKept(chosen, { ...chosen, paper: "night" }), "night").paper).toBe("eink");
  });

  describe("books of pages (PDF, CBZ, CBR)", () => {
    const PAGES = ["PDF", "CBZ", "CBR"];
    const night = { ...DEFAULT_LOOK, paper: "night" as const };
    const cream = { ...DEFAULT_LOOK, paper: "cream" as const };

    it("open on a light paper, the night one chosen for the others or brought by the theme", () => {
      for (const format of PAGES) {
        expect(lookUnder(night, undefined, format).paper).toBe("eink");
        expect(lookUnder(cream, "night", format).paper).toBe("eink");
        expect(lookUnder({ ...cream, themePaper: "night" }, "cream", format).paper).toBe("eink");
        // a light one is theirs too
        expect(lookUnder(cream, undefined, format).paper).toBe("cream");
        expect(lookUnder(night, "cream", format).paper).toBe("cream");
        expect(lookUnder({ ...night, themePaper: "cream" }, "night", format).paper).toBe("cream");
      }
    });

    it("keep the paper chosen in one of them for them alone, whatever the theme", () => {
      for (const brought of [undefined, "night", "cream"] as const) {
        const before = lookUnder(cream, brought).paper;
        const chosen = lookKept(cream, { ...lookUnder(cream, brought, "PDF"), paper: "night" }, brought, "PDF");
        expect(chosen).toEqual({ ...cream, pagesPaper: "night" });
        for (const format of PAGES) expect(lookUnder(chosen, brought, format).paper).toBe("night");
        expect(lookUnder(chosen, brought, "EPUB").paper).toBe(before);
        // and a light one again
        const back = lookKept(chosen, { ...lookUnder(chosen, brought, "CBZ"), paper: "eink" }, brought, "CBZ");
        expect(back).toEqual({ ...cream, pagesPaper: "eink" });
      }
    });

    it("are not put at night by a paper chosen in another book, nor by another setting", () => {
      for (const brought of [undefined, "cream"] as const) {
        const chosen = lookKept(cream, { ...lookUnder(cream, brought, "EPUB"), paper: "night" }, brought, "EPUB");
        expect(lookUnder(chosen, brought, "EPUB").paper).toBe("night");
        expect(chosen).not.toHaveProperty("pagesPaper");
        expect(lookUnder(chosen, brought, "CBZ").paper).toBe("eink");
      }
      // a setting other than the paper, changed in a comic, chooses no paper
      expect(lookKept(night, { ...lookUnder(night, undefined, "CBZ"), pages: 2 }, undefined, "CBZ")).toEqual({ ...night, pages: 2 });
    });

    it("are the only ones: every other format has the paper of all books", () => {
      for (const format of ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "FBZ", null]) {
        expect(lookUnder({ ...night, pagesPaper: "cream" }, undefined, format).paper).toBe("night");
        expect(lookUnder({ ...cream, pagesPaper: "cream" }, "night", format).paper).toBe("night");
      }
    });

    it("have their paper read from the notes, an odd one left out", () => {
      expect(readLook({ pagesPaper: "night" }).pagesPaper).toBe("night");
      expect(readLook({ pagesPaper: "pink" })).not.toHaveProperty("pagesPaper");
    });
  });
});

describe("the page", () => {
  it("is ink on Armarius's paper: one colour, no background of the book's own", () => {
    const css = pageStyles(DEFAULT_LOOK);
    expect(css).toContain("background: none !important");
    expect(css).toContain("color: #22211f !important");
    expect(css).toContain("font-size: 110% !important");
    expect(css).not.toContain("#000");
    expect(css).not.toContain("#fff");
  });

  it("imposes a typeface only when the reader asks for one", () => {
    expect(pageStyles(DEFAULT_LOOK)).not.toMatch(/body \*:not\([^)]*\) \{ font-family/);
    expect(pageStyles({ ...DEFAULT_LOOK, font: "atkinson" })).toMatch(/body \*:not\([^)]*\) \{ font-family: "Atkinson Hyperlegible Next"[^}]*!important/);
    expect(pageStyles({ ...DEFAULT_LOOK, font: "garamond" })).toMatch(/font-family: "EB Garamond"[^}]*!important/);
    expect(readLook({ font: "serif" }).font).toBe("literata");
  });

  it("dims pictures at night", () => {
    expect(pageStyles({ ...DEFAULT_LOOK, paper: "night" })).toContain("brightness(0.82)");
    expect(pageStyles(DEFAULT_LOOK)).not.toContain("brightness");
  });
});

describe("typefaces for reading", () => {
  it("ships every typeface offered, in regular, italic and bold", () => {
    const css = fontFaces("http://tauri.localhost/");
    const { song: _song, wenkai: _wenkai, ...western } = FONT_FACES;
    for (const { stack } of Object.values(western)) {
      const family = /^"([^"]+)"/.exec(stack)?.[1];
      expect(css).toContain(`font-family: "${family}"; font-style: normal; font-weight: 400;`);
      expect(css).toContain(`font-family: "${family}"; font-style: italic; font-weight: 400;`);
      expect(css).toContain(`font-family: "${family}"; font-style: normal; font-weight: 700;`);
    }
    // addresses that hold inside a book's page, whose own address is a blob
    expect(css).not.toMatch(/url\("\//);
  });

  /** The characters a family's files draw, as its rules say. */
  const drawn = (css: string, family: string) => {
    const ranges = [...css.matchAll(new RegExp(`font-family: "${family}";[^}]*unicode-range: ([^;]+);`, "g"))].flatMap(([, list]) => list.split(","));
    const bounds = ranges.map((range) => {
      const [from, to = from] = range.replace("U+", "").split("-");
      return [parseInt(from.replace(/\?/g, "0"), 16), parseInt(to.replace(/\?/g, "F"), 16)];
    });
    return (character: string) => bounds.some(([from, to]) => character.codePointAt(0)! >= from && character.codePointAt(0)! <= to);
  };

  it("draws Chinese with either of the two offered for it: every character of the window's own words", () => {
    const css = fontFaces("http://tauri.localhost/");
    const words = [...new Set([...JSON.stringify(zhHans)].filter((character) => /\p{Script=Han}|[，。、；：？！“”（）《》—…]/u.test(character)))];
    expect(words.length).toBeGreaterThan(800);
    for (const family of ["Noto Serif SC", "LXGW WenKai"]) {
      const draws = drawn(css, family);
      expect(
        words.filter((character) => !draws(character)),
        family,
      ).toEqual([]);
    }
  });

  it("gives a page the hundred files of a Chinese typeface when it is chosen, and no other time", () => {
    const [none, song, wenkai] = (["garamond", "song", "wenkai"] as const).map((font) => pageStyles({ ...DEFAULT_LOOK, font }));
    expect(none).not.toMatch(/Noto Serif SC|LXGW WenKai/);
    // (its apostrophe is as wide as a Chinese character: outside of what a book says is Chinese, Literata's)
    expect(song).toMatch(/body \*:lang\(zh\):not\([^)]*\) \{ font-family: "Noto Serif SC"[^}]*!important/);
    expect(song).toMatch(/body \*:not\([^)]*\) \{ font-family: "Literata", "Noto Serif SC"[^}]*!important/);
    expect(song).toContain(`@font-face { font-family: "Noto Serif SC"`);
    expect(song).not.toContain("LXGW WenKai");
    expect(wenkai).toMatch(/body \*:not\([^)]*\) \{ font-family: "LXGW WenKai"[^}]*!important/);
    expect(wenkai).toContain(`@font-face { font-family: "LXGW WenKai"`);
    expect(wenkai).not.toContain(`"Noto Serif SC"; font-style`);
  });

  it("offers them to a book in Chinese, in a window in Simplified Chinese, and where one is in use", () => {
    const [chinese, french] = [["zho"], ["fra"]].map((languages) => ({ languages }) as Book);
    const without = FONTS.filter((font) => font !== "song" && font !== "wenkai");
    expect(fontsFor(DEFAULT_LOOK, french, "fr")).toEqual(without);
    expect(fontsFor(DEFAULT_LOOK, french, "ja")).toEqual(without);
    expect(fontsFor(DEFAULT_LOOK, chinese, "fr")).toEqual(FONTS);
    expect(fontsFor(DEFAULT_LOOK, french, "zh-Hans")).toEqual(FONTS);
    expect(fontsFor({ ...DEFAULT_LOOK, font: "wenkai" }, french, "fr")).toEqual(FONTS);
    expect(readLook({ font: "wenkai" }).font).toBe("wenkai");
  });
});
