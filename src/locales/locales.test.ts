import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { LANGUAGES, matchLanguage } from "../languages";

const DIR = __dirname;
const PLURAL = /_(zero|one|two|few|many|other)$/;

type Tree = { [key: string]: string | Tree };

function flatten(tree: Tree, prefix = ""): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(tree)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === "string") out[path] = value;
    else Object.assign(out, flatten(value, path));
  }
  return out;
}

function load(code: string): Record<string, string> {
  return flatten(JSON.parse(readFileSync(join(DIR, `${code}.json`), "utf8")));
}

/** Interpolated variable names, without their formatting ({{count, number}} → count). */
function variables(text: string): string[] {
  return [...text.matchAll(/\{\{\s*([\w.]+)/g)].map((m) => m[1]).sort();
}

const english = load("en");
const pluralBases = new Set(
  Object.keys(english)
    .filter((k) => PLURAL.test(k))
    .map((k) => k.replace(PLURAL, "")),
);
const singleKeys = Object.keys(english).filter((k) => !PLURAL.test(k));

describe("locale files", () => {
  it("has one file per interface language, and no other", () => {
    const files = readdirSync(DIR)
      .filter((f) => f.endsWith(".json"))
      .map((f) => f.replace(/\.json$/, ""))
      .sort();
    expect(files).toEqual(LANGUAGES.map((l) => l.code).sort());
  });

  for (const { code } of LANGUAGES) {
    describe(code, () => {
      const messages = load(code);
      const categories = new Intl.PluralRules(code).resolvedOptions().pluralCategories;

      it("translates every key", () => {
        const missing = singleKeys.filter((k) => !(k in messages));
        expect(missing).toEqual([]);
      });

      it("has every plural form its language needs", () => {
        const missing: string[] = [];
        for (const base of pluralBases) {
          for (const category of categories) {
            if (!(`${base}_${category}` in messages)) missing.push(`${base}_${category}`);
          }
        }
        expect(missing).toEqual([]);
      });

      it("has no key that English does not have", () => {
        const extra = Object.keys(messages).filter((k) => !(k in english) && !pluralBases.has(k.replace(PLURAL, "")));
        expect(extra).toEqual([]);
      });

      it("keeps the same variables as English", () => {
        const wrong: string[] = [];
        for (const [key, text] of Object.entries(messages)) {
          const base = key.replace(PLURAL, "");
          const reference = english[key] ?? english[`${base}_other`];
          if (!reference) continue;
          // A plural form may spell the number out ("كتاب واحد", "ספר אחד") and drop {{count}}.
          const expected = variables(reference).filter((v) => !(pluralBases.has(base) && v === "count"));
          const actual = variables(text).filter((v) => v !== "count");
          if (expected.filter((v) => v !== "count").join() !== actual.join()) wrong.push(key);
        }
        expect(wrong).toEqual([]);
      });
    });
  }
});

describe("a plural form that is not always one", () => {
  // "one" is 1 in English, and 1, 21, 31, 101… in Russian and Ukrainian: "21 книга… Она" spoke of a single book
  it.each([
    ["ru", /(?:^|[^а-яё])(?:она|её)(?![а-яё])/i],
    ["uk", /(?:^|[^а-яіїєґ])(?:вона|її)(?![а-яіїєґ])/i],
  ])("the question before books are added does not speak of a single book, in %s", (code, single) => {
    const messages = load(code);
    for (const key of ["add.confirm_one", "add.confirmCopy_one", "add.confirmSome_one"]) expect(messages[key]).not.toMatch(single);
  });
});

describe("the reader is addressed one way in a language", () => {
  // German said "Neu in deinen Reihen" among "Ihre Reihen", Dutch "uw" in 34 strings among 256 "je",
  // Italian "voi" and "Lei" in 15 among "tu", Hebrew one person in 32 among several: each language keeps to one
  it.each([
    ["de", "dein\\p{L}*|dich|dir|du"],
    ["es", "tú|tus?|ti|contigo"],
    ["fr", "tu|toi|tes|ta|ton"],
    ["he", "שלך|משלך|אותך|לך|בקשתך|הגעת|סיימת|התחברת|שתבחר|תן|הנח|גרור"],
    ["it", "voi|vostr[aeio]|potete|dovete|avete|riprovate|tornate|accedete|scrivete|acceda|aggiunga|crei|faccia"],
    ["nl", "u|uw|uwe|uzelf"],
    ["ru", "ты|тебя|тебе|тво\\p{L}+"],
    ["tr", "sen|senin|sana|seni"],
    ["uk", "ти|тебе|тобі|тво\\p{L}+"],
  ])("in %s", (code, other) => {
    const said = new RegExp(`(?<!\\p{L})(?:${other})(?!\\p{L})`, "iu");
    expect(Object.entries(load(code)).filter(([, text]) => said.test(text))).toEqual([]);
  });
});

describe("the words of a narrow button", () => {
  // "Reprendre la lecture (0 %)" went to a second line: the button beside "⋯" has room for some 21 letters
  it.each(readdirSync(DIR).filter((f) => f.endsWith(".json")))("takes a book up again in few words: %s", (file) => {
    expect(load(file.replace(".json", ""))["reading.resume"].replace("{{percent}}", "99 %").length).toBeLessThanOrEqual(21);
  });
});

describe("system language matching", () => {
  it.each([
    ["fr-FR", "fr"],
    ["fr-BE", "fr"],
    ["zh-CN", "zh-Hans"],
    ["zh-TW", "zh-Hant"],
    ["zh-Hant-HK", "zh-Hant"],
    ["pt-PT", "pt-BR"],
    ["iw-IL", "he"],
    ["ar-EG", "ar"],
    ["sv-SE", null],
  ])("%s → %s", (tag, expected) => {
    expect(matchLanguage(tag)).toBe(expected);
  });
});
