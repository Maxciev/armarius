// @vitest-environment jsdom
// The system's bin in its own words (session 75g of the audit): "Trash" on a Mac, Linux's own
// word, Windows's "recycle bin" as it was; in the seventeen languages, one way for the three.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import en from "./locales/en.json";
import { BIN_WORDS, binWords, systemOf, type System } from "./systemWords";

const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

const DIR = join(__dirname, "locales");
const LANGUAGES = readdirSync(DIR)
  .filter((f) => f.endsWith(".json"))
  .map((f) => f.replace(/\.json$/, ""));
const read = (language: string): unknown => JSON.parse(readFileSync(join(DIR, `${language}.json`), "utf8"));

type Tree = { [key: string]: string | Tree };
const flat = (tree: Tree, prefix = ""): [string, string][] =>
  Object.entries(tree).flatMap(([key, value]) => (typeof value === "string" ? [[prefix + key, value] as [string, string]] : flat(value, `${prefix}${key}.`)));
const PLURAL = /_(zero|one|two|few|many|other)$/;

/** The keys whose English says "recycle bin" (each plural form of them, in any language). */
const binKeys = new Set(flat(en as Tree).flatMap(([key, said]) => (/recycle bin/.test(said) ? [key.replace(PLURAL, "")] : [])));
const ofTheBin = (key: string) => binKeys.has(key.replace(PLURAL, ""));

afterEach(() => vi.restoreAllMocks());

describe("the system", () => {
  it("is told by what the window's engine says of itself", () => {
    expect([MAC, WINDOWS, LINUX].map((agent) => systemOf(agent))).toEqual(["mac", "windows", "linux"]);
  });
});

describe("the system's bin", () => {
  it("is the recycle bin on Windows, the Trash on a Mac and on Linux, in English", () => {
    const sentence = (system: System) => (binWords(en, en, "en", system) as typeof en).found.toBin;
    expect([sentence("windows"), sentence("mac"), sentence("linux")]).toEqual(["Send to the recycle bin", "Send to the Trash", "Send to the Trash"]);
    expect((binWords(en, en, "en", "mac") as typeof en).selection.removed_other).toBe("{{count, number}} books were removed from your library. Their folders are in the Trash.");
  });

  it("is the library's own bin as it was, on every system", () => {
    for (const system of ["mac", "linux"] as System[]) {
      const turned = binWords(en, en, "en", system) as typeof en;
      expect([turned.bin.title, turned.attach.replace]).toEqual([en.bin.title, en.attach.replace]);
    }
  });

  for (const language of LANGUAGES) {
    it(`leaves no word of Windows's on a Mac or on Linux, and changes nothing else: ${language}`, () => {
      const words = read(language) as Tree;
      expect(binWords(words, en, language, "windows")).toBe(words);
      for (const system of ["mac", "linux"] as System[]) {
        const turned = new Map(flat(binWords(words, en, language, system) as Tree));
        const table = BIN_WORDS[language];
        for (const [key, said] of flat(words)) {
          if (!ofTheBin(key) || !table?.[system]) expect(turned.get(key), `${system} ${key}`).toBe(said);
          else expect(turned.get(key), `${system} ${key}`).not.toMatch(table.windows);
        }
      }
    });
  }

  it("has a sentence of the bin in every language for each key English has", () => {
    expect(binKeys.size).toBeGreaterThanOrEqual(22);
    for (const language of LANGUAGES) {
      const keys = new Set(flat(read(language) as Tree).map(([key]) => key.replace(PLURAL, "")));
      expect(
        [...binKeys].filter((key) => !keys.has(key)),
        language,
      ).toEqual([]);
    }
  });
});

describe("the words the window is given", () => {
  it("say the Trash on a Mac, and Ctrl is ⌘ there still", async () => {
    vi.resetModules();
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue(MAC);
    const { default: i18n } = await import("./i18n");
    await i18n.changeLanguage("en");
    expect(i18n.t("found.toBin")).toBe("Send to the Trash");
    expect(i18n.t("errors.notInSystemBin")).toContain("Trash");
    expect(i18n.t("gesture.stopped")).toBe("Stopped. ⌘Z undoes the rest.");
  });

  it("say the recycle bin on Windows", async () => {
    vi.resetModules();
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue(WINDOWS);
    const { default: i18n } = await import("./i18n");
    await i18n.changeLanguage("en");
    expect(i18n.t("found.toBin")).toBe("Send to the recycle bin");
  });
});
