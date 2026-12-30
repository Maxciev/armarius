import { describe, expect, it } from "vitest";
import { detectBookLanguage, languageFromScript, normalizeLanguage } from "./languages";
import { SOURCES, sourcesFor } from "./sources";

describe("normalizeLanguage", () => {
  it.each([
    ["eng", "en"],
    ["fre", "fr"],
    ["fra", "fr"],
    ["ger", "de"],
    ["chi", "zh"],
    ["jpn", "ja"],
    ["heb", "he"],
    ["iw", "he"],
    ["pt-BR", "pt"],
    ["und", null],
    ["", null],
    [null, null],
  ])("%s → %s", (code, expected) => {
    expect(normalizeLanguage(code)).toBe(expected);
  });
});

describe("languageFromScript", () => {
  it.each([
    ["ノルウェイの森", "ja"],
    ["채식주의자", "ko"],
    ["三体", "zh"],
    ["Мастер и Маргарита", "ru"],
    ["Їжак у тумані", "uk"],
    ["ثلاثية القاهرة", "ar"],
    ["סיפור על אהבה וחושך", "he"],
    ["Mort", null],
  ])("%s → %s", (title, expected) => {
    expect(languageFromScript(title)).toBe(expected);
  });
});

describe("detectBookLanguage", () => {
  it("trusts the language stated in calibre first", () => {
    expect(detectBookLanguage({ languages: ["fra"], title: "Mort" })).toEqual({ language: "fr", source: "calibre", confidence: "high" });
  });

  it("falls back on the writing system of the title", () => {
    expect(detectBookLanguage({ languages: [], title: "三体" })).toEqual({ language: "zh", source: "script", confidence: "medium" });
  });

  it("says when it does not know", () => {
    expect(detectBookLanguage({ languages: [], title: "Mort" }).language).toBeNull();
  });
});

describe("sourcesFor", () => {
  it("asks the national library first for a French book, and keeps Apple and Amazon", () => {
    const plan = sourcesFor("fr");
    expect(plan.national.map((s) => s.id)).toContain("bnf");
    expect(plan.universal.map((s) => s.id)).toEqual(expect.arrayContaining(["apple-books", "amazon", "wikidata"]));
    expect(plan.appleStorefronts).toEqual(["fr", "us"]);
    expect(plan.amazonMarketplace).toBe("amazon.fr");
  });

  it("asks Italy's catalogue first for an Italian book", () => {
    const plan = sourcesFor("it");
    expect(plan.national[0]).toMatchObject({ id: "sbn", status: "active", access: "open" });
    expect(plan.appleStorefronts).toEqual(["it", "us"]);
  });

  it("asks Germany's national library first for a German book", () => {
    const plan = sourcesFor("de");
    expect(plan.national[0]).toMatchObject({ id: "dnb", status: "active", access: "open" });
    expect(plan.appleStorefronts).toEqual(["de", "us"]);
  });

  it("asks Spain's national library first for a Spanish book", () => {
    const plan = sourcesFor("es");
    expect(plan.national[0]).toMatchObject({ id: "bne", status: "active", access: "open" });
    expect(plan.appleStorefronts).toEqual(["es", "us"]);
  });

  it("asks Poland's national library first for a Polish book", () => {
    const plan = sourcesFor("pl");
    expect(plan.national[0]).toMatchObject({ id: "bn-pl", status: "active", access: "open" });
    expect(plan.appleStorefronts).toEqual(["pl", "us"]);
  });

  it("says why of each source it does not ask", () => {
    for (const source of SOURCES.filter((s) => s.status !== "active")) expect(source.note, source.id).toBeTruthy();
  });

  it("never proposes a closed source", () => {
    const ids = [...sourcesFor("zh").national, ...sourcesFor("fr").national].map((s) => s.id);
    expect(ids).not.toContain("douban");
    expect(ids).not.toContain("babelio");
  });

  it("uses the Japanese national library and storefronts for Japanese books", () => {
    const plan = sourcesFor("ja");
    expect(plan.national.map((s) => s.id)).toEqual(expect.arrayContaining(["openbd", "ndl"]));
    expect(plan.appleStorefronts).toEqual(["jp", "us"]);
    expect(plan.amazonMarketplace).toBe("amazon.co.jp");
  });

  it("falls back on universal sources when the language is unknown", () => {
    const plan = sourcesFor(null);
    expect(plan.national).toEqual([]);
    expect(plan.universal.length).toBeGreaterThan(3);
    expect(plan.appleStorefronts).toEqual(["us"]);
  });

  it("asks Apple's store of the language, then the American one, never the same twice", () => {
    expect(sourcesFor("ru").appleStorefronts).toEqual(["ru", "us"]);
    expect(sourcesFor("en").appleStorefronts).toEqual(["us"]);
  });

  it("has unique identifiers", () => {
    const ids = SOURCES.map((s) => s.id);
    expect(new Set(ids).size).toBe(ids.length);
  });
});
