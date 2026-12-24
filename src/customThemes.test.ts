// @vitest-environment jsdom
// The user's themes, kept in two lists: a file of version 1 where every Armarius reads it, one of
// version 2 or later where an Armarius up to 0.9.3 does not look, since it writes its list back
// with only what it reads.
import { beforeEach, describe, expect, it } from "vitest";
import { addCustomTheme, CUSTOM_THEMES_KEY, LATER_THEMES_KEY, removeCustomTheme, storedCustomThemes, type CustomTheme } from "./customThemes";
import { READY_MADE_FILES } from "./readyMade";
import { bringSetup, readSetup, setupText, wearSettings } from "./setup";
import { MADE } from "./testing/madeThemes";
import { readThemeFile, type ThemeFile } from "./themes";
import { windowSettings } from "./windowSettings";

const taken = (raw: unknown): ThemeFile => {
  const read = readThemeFile(raw);
  if (!("theme" in read)) throw new Error(JSON.stringify(read.problems));
  return read.theme;
};
const first = (name: string) => taken({ ...(READY_MADE_FILES.neon as object), name });
const second = (name: string) => taken({ ...(MADE[0] as object), name });

const names = () => storedCustomThemes().map((t) => t.file.name);
const at = (key: string) => JSON.parse(localStorage.getItem(key) ?? "null");
/** What an Armarius 0.9.3 does when a theme is added to its list or taken from it: read, keep what version 1 reads, write back. */
function by093(change: (list: CustomTheme[]) => CustomTheme[]) {
  const list = (at(CUSTOM_THEMES_KEY) ?? []) as CustomTheme[];
  localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify(change(list.filter((entry) => entry.file.armariusTheme === 1))));
}

beforeEach(() => localStorage.clear());

describe("the user's themes, beside an older Armarius", () => {
  it("are one list in the order they were kept in, each version under its own key", () => {
    for (const theme of [first("A"), second("B"), first("C"), second("D")]) addCustomTheme(theme);
    expect(names()).toEqual(["A", "B", "C", "D"]);
    expect(at(CUSTOM_THEMES_KEY).map((t: CustomTheme) => t.file.name)).toEqual(["A", "C"]);
    expect(at(LATER_THEMES_KEY).themes.map((t: CustomTheme) => t.file.name)).toEqual(["B", "D"]);
  });

  it("are all there after 0.9.3 added one and took one away, its own at the end", () => {
    for (const theme of [first("A"), second("B"), first("C"), second("D")]) addCustomTheme(theme);
    by093((list) => [...list, { id: "added-by-093", file: first("E") }]);
    expect(names()).toEqual(["A", "B", "C", "D", "E"]);
    by093((list) => list.filter((t) => t.file.name !== "A"));
    expect(names()).toEqual(["B", "C", "D", "E"]);
    // and the next change made here keeps that order
    addCustomTheme(second("F"));
    expect(names()).toEqual(["B", "C", "D", "E", "F"]);
    by093(() => []);
    expect(names()).toEqual(["B", "D", "F"]);
  });

  it("are moved from the first list, where a trial of version 2 left some, at the next change", () => {
    localStorage.setItem(
      CUSTOM_THEMES_KEY,
      JSON.stringify([
        { id: "b", file: second("B") },
        { id: "a", file: first("A") },
      ]),
    );
    expect(names()).toEqual(["B", "A"]);
    addCustomTheme(first("C"));
    expect(names()).toEqual(["B", "A", "C"]);
    expect(at(CUSTOM_THEMES_KEY).map((t: CustomTheme) => t.file.name)).toEqual(["A", "C"]);
    expect(at(LATER_THEMES_KEY).themes).toMatchObject([{ id: "b" }]);
  });

  it("keep what a later version of the format left, in either list, without showing it", () => {
    const later = (id: string) => ({ id, file: { ...second(id), armariusTheme: 3, unheard: "of" } });
    localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify([later("x"), { id: "of-nobody", file: { name: "Nothing" } }]));
    localStorage.setItem(LATER_THEMES_KEY, JSON.stringify({ order: ["y", "x"], themes: [later("y")] }));
    expect(names()).toEqual([]);
    const id = addCustomTheme(second("B"));
    expect(names()).toEqual(["B"]);
    removeCustomTheme(id);
    expect(at(LATER_THEMES_KEY)).toEqual({ order: ["y", "x"], themes: [later("y"), later("x")] });
    expect(at(CUSTOM_THEMES_KEY)).toEqual([]);
  });

  it("leave no second list once none of a later version is kept, and one list that does not read costs the other nothing", () => {
    const id = addCustomTheme(second("B"));
    addCustomTheme(first("A"));
    localStorage.setItem(CUSTOM_THEMES_KEY, "{not a list");
    expect(names()).toEqual(["B"]);
    removeCustomTheme(id);
    expect(names()).toEqual([]);
    expect(localStorage.getItem(LATER_THEMES_KEY)).toBeNull();
    addCustomTheme(first("A"));
    localStorage.setItem(LATER_THEMES_KEY, "[]");
    expect(names()).toEqual(["A"]);
  });

  it("are worn, and go to another computer with a setup, whichever list they are in", async () => {
    addCustomTheme(first("A"));
    const id = addCustomTheme(second("B"));
    wearSettings({ theme: `custom:${id}` });
    expect(windowSettings().theme).toBe(`custom:${id}`);
    const setup = readSetup(await setupText())!;
    expect(setup.themes).toHaveLength(2);
    // (the choice is read again when the second list alone changes)
    removeCustomTheme(id);
    expect(windowSettings().theme).toBe("system");
    localStorage.clear();
    await bringSetup(setup);
    expect(names()).toEqual(["A", "B"]);
    expect(windowSettings().theme).toBe(`custom:${storedCustomThemes()[1].id}`);
    expect(at(LATER_THEMES_KEY).themes).toHaveLength(1);
  });
});
