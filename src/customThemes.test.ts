// @vitest-environment jsdom
// The user's themes, kept whole under a key an Armarius up to 0.9.3 does not know, and given to it as
// a copy: it writes its list back with only what it reads, and forgets a theme chosen it does not find.
import { beforeEach, describe, expect, it } from "vitest";
import { addCustomTheme, COPIES_KEY, removeCustomTheme, storedCustomThemes, WHOLE_THEMES_KEY, type CustomTheme } from "./customThemes";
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
/** A file of version 1 with three words 0.9.3 does not know: its dress, its letters, its scene. */
const omarchy = (name: string) => taken({ ...(READY_MADE_FILES.tiles as object), name });

const names = () => storedCustomThemes().map((t) => t.file.name);
const at = (key: string) => JSON.parse(localStorage.getItem(key) ?? "null");
const inKey = (key: string): string[] => (key === WHOLE_THEMES_KEY ? at(key).themes : at(key)).map((t: CustomTheme) => t.file.name);

/** A theme as 0.9.3 reads it: nothing of a version it does not know, and without the words added to version 1 since. */
function readBy093(file: ThemeFile): ThemeFile[] {
  if (file.armariusTheme !== 1) return [];
  const { dress, scene, shape, ...theme } = taken(file);
  const face = (name: string | undefined) => (name === "jetbrains" ? undefined : name);
  return [
    JSON.parse(
      JSON.stringify({
        ...theme,
        dress: dress === "tiles" ? undefined : dress,
        scene: scene?.kind === "pixels" ? undefined : scene,
        shape: shape && { radius: shape.radius, text: face(shape.text), titles: face(shape.titles) },
      }),
    ),
  ];
}
const listOf093 = () => ((at(COPIES_KEY) ?? []) as CustomTheme[]).flatMap(({ id, file }) => readBy093(file).map((read) => ({ id, file: read })));
/** What 0.9.3 does when a theme is added to its list or taken from it: read, keep what it understood, write back. */
const by093 = (change: (list: CustomTheme[]) => CustomTheme[]) => localStorage.setItem(COPIES_KEY, JSON.stringify(change(listOf093())));
/** What 0.9.3 does as it opens: a theme chosen that is not in its list is forgotten. */
function open093(): ThemeFile | undefined {
  const worn = listOf093().find((t) => `custom:${t.id}` === localStorage.getItem("armarius.theme"));
  if (!worn) localStorage.removeItem("armarius.theme");
  return worn?.file;
}

beforeEach(() => localStorage.clear());

describe("the user's themes, beside an older Armarius", () => {
  it("are kept whole in the order they came, and given to it in files of version 1 under the same ids", () => {
    for (const theme of [first("A"), second("B"), omarchy("C")]) addCustomTheme(theme);
    expect(names()).toEqual(["A", "B", "C"]);
    expect(storedCustomThemes()[1].file).toEqual(second("B"));
    expect(inKey(WHOLE_THEMES_KEY)).toEqual(["A", "B", "C"]);
    expect(inKey(COPIES_KEY)).toEqual(["A", "B", "C"]);
    expect(at(COPIES_KEY).map((t: CustomTheme) => t.id)).toEqual(storedCustomThemes().map((t) => t.id));
    expect(at(COPIES_KEY).map((t: CustomTheme) => t.file.armariusTheme)).toEqual([1, 1, 1]);
    // (a file of version 1 as it is; of version 2, nothing version 1 does not say)
    expect(at(COPIES_KEY)[2]).toEqual(at(WHOLE_THEMES_KEY).themes[2]);
    const copy = at(COPIES_KEY)[1].file;
    expect(copy.colors).toEqual(second("B").colors);
    for (const word of ["corners", "frames", "column", "titles", "covers", "panels", "buttons", "fields"]) expect(copy, word).not.toHaveProperty(word);
  });

  it("have their dress, their letters and their scene after it wrote its list, one added and one removed", () => {
    const whole = omarchy("Mine");
    expect([whole.dress, whole.shape?.text, whole.shape?.titles, whole.scene?.kind]).toEqual(["tiles", "jetbrains", "jetbrains", "pixels"]);
    addCustomTheme(whole);
    const gone = addCustomTheme(first("Gone"));
    by093((list) => [...list, { id: "added-by-093", file: first("Theirs") }]);
    by093((list) => list.filter((t) => t.id !== gone));
    expect(at(COPIES_KEY)[0].file).not.toHaveProperty("dress"); // (the copy is spoiled)
    expect(storedCustomThemes()[0].file).toEqual(whole);
    // and so they are after the next change made here, which mends the copy
    addCustomTheme(second("B"));
    expect(storedCustomThemes()[0].file).toEqual(whole);
    expect(at(COPIES_KEY)[0].file.dress).toBe("tiles");
  });

  it("of version 2, worn: it draws the copy in the theme's colours, and the choice holds", () => {
    const id = addCustomTheme(second("B"));
    wearSettings({ theme: `custom:${id}` });
    const drawn = open093();
    expect(drawn).toMatchObject({ armariusTheme: 1, name: "B", dark: false, colors: second("B").colors, paper: "cream" });
    by093((list) => [...list, { id: "added-by-093", file: first("Theirs") }]);
    expect(localStorage.getItem("armarius.theme")).toBe(`custom:${id}`);
    expect(windowSettings().theme).toBe(`custom:${id}`);
    expect(storedCustomThemes().find((t) => t.id === id)!.file).toEqual(second("B"));
  });

  it("are never there twice, keep their order, and one removed there is still here", () => {
    for (const theme of [first("A"), second("B"), omarchy("C"), second("D")]) addCustomTheme(theme);
    by093((list) => [...list, { id: "added-by-093", file: first("E") }]);
    expect(names()).toEqual(["A", "B", "C", "D", "E"]);
    by093((list) => list.filter((t) => t.file.name !== "A" && t.file.name !== "D").reverse());
    expect(names()).toEqual(["A", "B", "C", "D", "E"]);
    // the next change made here takes what it added, whole, and gives it everything again
    const last = addCustomTheme(second("F"));
    expect(names()).toEqual(["A", "B", "C", "D", "E", "F"]);
    expect(inKey(WHOLE_THEMES_KEY)).toEqual(names());
    expect(inKey(COPIES_KEY)).toEqual(names());
    by093(() => []);
    expect(names()).toEqual(["A", "B", "C", "D", "E", "F"]);
    // one removed here is gone from both
    removeCustomTheme(last);
    expect(names()).toEqual(["A", "B", "C", "D", "E"]);
    expect(inKey(COPIES_KEY)).toEqual(names());
  });

  it("kept before there were two lists, or by a trial that kept the versions apart, are taken whole at the next change", () => {
    const entry = (id: string, file: ThemeFile) => ({ id, file });
    localStorage.setItem(COPIES_KEY, JSON.stringify([entry("b", second("B")), entry("a", omarchy("A"))]));
    expect(names()).toEqual(["B", "A"]);
    addCustomTheme(first("C"));
    expect(inKey(WHOLE_THEMES_KEY)).toEqual(["B", "A", "C"]);
    expect(at(COPIES_KEY).map((t: CustomTheme) => t.file.armariusTheme)).toEqual([1, 1, 1]);
    // the trial's: version 1 in one list, version 2 in the other, with the order of both
    localStorage.setItem(COPIES_KEY, JSON.stringify([entry("a", omarchy("A")), entry("c", first("C")), entry("later", first("Later"))]));
    localStorage.setItem(WHOLE_THEMES_KEY, JSON.stringify({ order: ["a", "b", "c", "d"], themes: [entry("b", second("B")), entry("d", second("D"))] }));
    expect(names()).toEqual(["A", "B", "C", "D", "Later"]);
    addCustomTheme(first("E"));
    expect(names()).toEqual(["A", "B", "C", "D", "Later", "E"]);
    expect(storedCustomThemes()[0].file).toEqual(omarchy("A"));
    expect(at(WHOLE_THEMES_KEY)).not.toHaveProperty("order");
  });

  it("of a later version of the format stay as they are, shown by their copy where they have one", () => {
    const later = (id: string) => ({ id, file: { ...second(id), armariusTheme: 3, unheard: "of" } });
    localStorage.setItem(COPIES_KEY, JSON.stringify([later("x"), { id: "z", file: first("Z") }, { id: "of-nobody", file: { name: "Nothing" } }]));
    localStorage.setItem(WHOLE_THEMES_KEY, JSON.stringify({ themes: [later("y"), later("z")] }));
    expect(names()).toEqual(["Z"]);
    const id = addCustomTheme({ ...second("B") });
    expect(names()).toEqual(["Z", "B"]);
    removeCustomTheme(id);
    expect(at(WHOLE_THEMES_KEY)).toEqual({ themes: [later("y"), later("z"), later("x")] });
    // (no copy can be made of a file that is not read; one a later Armarius made is left)
    expect(inKey(COPIES_KEY)).toEqual(["Z"]);
  });

  it("keep words of a file this version does not understand, whatever changes beside it", () => {
    const file = { ...first("A"), unheard: "of" };
    localStorage.setItem(WHOLE_THEMES_KEY, JSON.stringify({ themes: [{ id: "a", file }] }));
    addCustomTheme(second("B"));
    expect(at(WHOLE_THEMES_KEY).themes[0].file).toMatchObject({ unheard: "of" });
    expect(storedCustomThemes()[0].file).not.toHaveProperty("unheard");
  });

  it("lose nothing when one of the two lists does not read", () => {
    addCustomTheme(second("B"));
    localStorage.setItem(COPIES_KEY, "{not a list");
    expect(names()).toEqual(["B"]);
    addCustomTheme(omarchy("A"));
    for (const broken of ["[]", "{", '{"themes":{}}', '{"themes":[null,3]}']) {
      localStorage.setItem(WHOLE_THEMES_KEY, broken);
      expect(names(), broken).toEqual(["B", "A"]);
    }
  });

  it("wear no dress in the copy whose own states would not read on their colours", () => {
    const { colors } = second("B");
    const dressed = taken({ armariusTheme: 2, name: "Pale street", dress: "street", colors });
    const night = taken({ ...(READY_MADE_FILES.neon as object), armariusTheme: 2, name: "Night street" });
    addCustomTheme(dressed);
    addCustomTheme(night);
    expect(storedCustomThemes()[0].file.dress).toBe("street");
    expect(at(COPIES_KEY).map((t: CustomTheme) => t.file.dress)).toEqual([undefined, "street"]);
  });

  it("are worn, and go to another computer with a setup", async () => {
    addCustomTheme(first("A"));
    const id = addCustomTheme(second("B"));
    wearSettings({ theme: `custom:${id}` });
    const setup = readSetup(await setupText())!;
    expect(setup.themes).toHaveLength(2);
    removeCustomTheme(id);
    expect(windowSettings().theme).toBe("system");
    localStorage.clear();
    await bringSetup(setup);
    expect(names()).toEqual(["A", "B"]);
    expect(windowSettings().theme).toBe(`custom:${storedCustomThemes()[1].id}`);
    expect(storedCustomThemes()[1].file).toEqual(second("B"));
  });
});
