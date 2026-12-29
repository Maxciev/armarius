// @vitest-environment jsdom
// The small words of the French window (the journal, "Version 0.8.0"): the curved apostrophe, the
// space before a colon, a size as every other size, a book's languages by their names.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeAll, describe, expect, it } from "vitest";
import i18n from "./i18n";
import { fmtBytes } from "./library";
import { cardLabel, valueText } from "./components/FolderFound";

type Tree = { [key: string]: string | Tree };
function strings(tree: Tree, prefix = ""): [string, string][] {
  return Object.entries(tree).flatMap(([key, value]) => (typeof value === "string" ? [[`${prefix}${key}`, value] as [string, string]] : strings(value, `${prefix}${key}.`)));
}
const french = strings(JSON.parse(readFileSync(resolve(__dirname, "locales/fr.json"), "utf8")) as Tree);

describe("the French window", () => {
  beforeAll(() => i18n.changeLanguage("fr"));

  it("writes the curved apostrophe, never the straight one", () => {
    expect(french.filter(([, text]) => text.includes("'")).map(([key]) => key)).toEqual([]);
  });

  it("puts a space before a colon, in its own sentence (not one the code makes)", () => {
    expect(french.filter(([, text]) => /[^\s{}]:(\s|$)/.test(text)).map(([key]) => key)).toEqual([]);
    expect(i18n.t("library.groupByShown", { shown: "Série" })).toBe("Grouper par : Série");
    expect(i18n.t("library.sortByShownWay", { shown: "Titre", way: "de A à Z" })).toBe("Trier par : Titre, de A à Z");
  });

  it("writes every size with the same space: 1 Mo as 924 ko", () => {
    const space = (text: string) => text.replace(/[\d,]/g, "").charCodeAt(0);
    expect(fmtBytes(1_000_000)).toBe("1\u00a0Mo");
    expect(fmtBytes(924_000)).toBe("924\u00a0ko");
    expect(space(fmtBytes(1_000_000))).toBe(space(fmtBytes(924_000)));
  });

  it("names a book's languages when two cards or two books are compared", () => {
    expect(valueText("languages", ["eng", "fra"])).toBe("anglais, français");
    expect(valueText("languages", ["por"])).toBe("portugais");
    expect(valueText("languages", [])).toBeNull();
  });

  it("writes the days a book was finished as days", () => {
    expect(valueText("finished", ["2024-03-02", "2026-12-28"])).toBe("2 mars 2024, 28 déc. 2026");
    expect(cardLabel(i18n.t, "finished")).toBe(i18n.t("readingLife.finishedDays"));
    expect(cardLabel(i18n.t, "aside")).toBe(i18n.t("readingLife.aside"));
  });
});

// What session 73's review read in the French window, and session 75g wrote again
describe("the French words the review read", () => {
  beforeAll(() => i18n.changeLanguage("fr"));

  it("says one book in the singular, and every gesture as it was", () => {
    expect(i18n.t("sort.takeBack", { count: 1, n: "1" })).toBe("Remettre 1 livre comme avant");
    expect(i18n.t("gesture.undone", { what: i18n.t("gesture.editMany", { books: "5 livres" }) })).toBe("Modifiés : 5 livres — annulé");
    expect(i18n.t("enhance.batch")).toBe("Améliorer les couvertures");
    expect(i18n.t("add.moved")).not.toMatch(/\bils\b/);
  });

  it("counts the series checked as labels, whatever the number", () => {
    expect(i18n.t("watch.summary", { checked: 1, notFound: 0, errors: 1 })).toBe("Vérifiées : 1 · introuvables : 0 · en échec : 1");
  });

  it("does not say the title of a book again under that title", () => {
    expect(i18n.t("attach.done", { format: "AZW3", title: "Mort" })).toBe("Fichier AZW3 joint");
  });
});

describe("the German words the review read", () => {
  beforeAll(() => i18n.changeLanguage("de"));

  it("reads a folder with no “Lektüre”, and an empty field with no gender", () => {
    expect([i18n.t("found.title"), i18n.t("found.said", { n: 2 })].join(" ")).not.toContain("Lektüre");
    expect(i18n.t("found.none")).toBe("leer");
  });

  it("calls an e-reader one name, and its short words are short", () => {
    const german = strings(JSON.parse(readFileSync(resolve(__dirname, "locales/de.json"), "utf8")) as Tree);
    expect(german.filter(([, text]) => text.includes("Lesegerät")).map(([key]) => key)).toEqual([]);
    expect([i18n.t("sort.ownType"), i18n.t("sort.fields.pubdate")]).toEqual(["Eigener Wert", "Erstausgabe"]);
  });
});
