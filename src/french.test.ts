// @vitest-environment jsdom
// The small words of the French window (the journal, "Version 0.8.0"): the curved apostrophe, the
// space before a colon, a size as every other size, a book's languages by their names.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeAll, describe, expect, it } from "vitest";
import i18n from "./i18n";
import { fmtBytes } from "./library";
import { valueText } from "./components/FolderFound";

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
});
