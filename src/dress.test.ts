import { describe, expect, it } from "vitest";
import { ATTRIBUTES, DRESSES, LISTS, NUMBERS, SETS, asWritten, attributesOf, drawingOf, numbersOf, readOwn, type Drawing, type Dress } from "./dress";
import { READY_MADE_FILES } from "./readyMade";
import { attribute, DRAWN } from "./testing/drawn";
import { MADE } from "./testing/madeThemes";
import { rulesOf, stylesheet } from "./testing/stylesheet";
import { barOf, contrast, drawnMarks, mix, readThemeFile, themeVars, type ThemeFile } from "./themes";

type Tree = Record<string, unknown>;
const NEON = READY_MADE_FILES.neon as unknown as Tree;
const LIGHT = MADE[0] as unknown as Tree;
/** The file with one key of it set, "part.key". */
function put(file: Tree, key: string, value: unknown): Tree {
  const [first, second] = key.split(".");
  return { ...file, [first]: second ? { ...(file[first] as Tree | undefined), [second]: value } : value };
}
function taken(file: unknown): ThemeFile {
  const read = readThemeFile(file);
  if (!("theme" in read)) throw new Error(JSON.stringify(read.problems));
  return read.theme;
}
const KEYS = [...Object.keys(LISTS), ...Object.keys(NUMBERS), "corners.sizes"];
/** Neon City's file without its dress, of version 2. */
const BARE: Tree = { ...NEON, armariusTheme: 2, dress: undefined, shape: undefined };

describe("a drawing, value by value", () => {
  it("has every value of the three dresses in the lists and within the bounds", () => {
    for (const dress of DRESSES) {
      const set = SETS[dress] as unknown as Tree;
      for (const [key, of] of Object.entries(LISTS)) expect(of, `${dress} ${key}`).toContain(set[key]);
      for (const [key, [from, to]] of Object.entries(NUMBERS)) expect(set[key] as number, `${dress} ${key}`).toSatisfy((n: number) => n >= from && n <= to);
      expect(readOwn(asWritten(SETS[dress]))).toEqual(Object.fromEntries(Object.entries(set).filter(([key]) => key !== "marks.lamp")));
    }
  });

  it("draws a dress and the same dress spelt out in a file alike", () => {
    for (const [id, dress] of [
      ["neon", "street"],
      ["lines", "grid"],
      ["tiles", "tiles"],
    ] as [keyof typeof READY_MADE_FILES, Dress][]) {
      const worn = taken(READY_MADE_FILES[id]);
      const written = asWritten(SETS[dress]);
      const spelt = taken({
        ...(READY_MADE_FILES[id] as object),
        ...written,
        armariusTheme: 2,
        dress: undefined,
        marks: { ...worn.marks, ...(written as Tree & { marks: object }).marks },
        shape: { ...worn.shape, ...written.shape },
      });
      const [one, other] = [drawnMarks(worn), drawnMarks(spelt)];
      // (its inks are worked out, and a dress alone sets Neon City's letters apart in every script)
      expect({ ...other, drawn: "set", ...(dress === "street" ? { apart: "all" } : {}) }).toEqual(one);
      expect(barOf(spelt)).toBe(barOf(worn));
      expect(themeVars(spelt)).toMatchObject(numbersOf(SETS[dress]));
      expect(themeVars(worn)).toMatchObject(numbersOf(SETS[dress]));
    }
  });

  it("lets a file change a dress, and the window as it is, one value at a time", () => {
    const changed = taken({ ...NEON, armariusTheme: 2, window: { layout: "apart", gap: 20 } });
    expect(drawnMarks(changed)).toMatchObject({ windowLayout: "apart", windowBar: "stamp", columnEntries: "slabs" });
    expect(themeVars(changed)["--window-gap"]).toBe("20px");
    expect(drawnMarks(taken({ ...BARE, titles: { rule: "double" } }))).toEqual({ drawn: "own", titlesRule: "double" });
    // nothing said of the drawing: nothing drawn
    expect(drawnMarks(taken(BARE))).toEqual({});
    expect(themeVars(taken(BARE))).not.toHaveProperty("--cut-m");
  });

  it("reads a file of version 1 as before: of the drawing, its dress and nothing else", () => {
    const own = Object.fromEntries(
      KEYS.map((key) => [key, key in LISTS ? LISTS[key as keyof typeof LISTS][1] : key === "corners.sizes" ? [1, 2, 3] : NUMBERS[key as keyof typeof NUMBERS][1]]),
    ) as unknown as Drawing;
    const said = { ...asWritten(own), marks: { ...(NEON.marks as object), lamp: "#ffcc00" }, shape: { ...(NEON.shape as object), size: "small" } };
    expect(taken({ ...NEON, ...said })).toEqual(taken(NEON));
    expect(taken(NEON).armariusTheme).toBe(1);
    // and the same in version 2 is all kept
    expect(taken({ ...NEON, ...said, armariusTheme: 2 })).toMatchObject({ armariusTheme: 2, ...said });
    for (const version of [0, 3, "2", null, undefined]) expect(readThemeFile({ ...NEON, armariusTheme: version })).toHaveProperty("problems");
  });

  it("takes no address, no text and no other value in any key", () => {
    const hostile: unknown[] = [
      "url(https://example.org/x.png)",
      "https://example.org/x",
      "javascript:alert(1)",
      "red; } * { display: none",
      "Armarius",
      "__proto__",
      "constructor",
      "",
      null,
      true,
      {},
      ["cut"],
      { toString: "cut" },
    ];
    for (const key of [...KEYS, "marks.lamp"])
      for (const value of hostile) {
        const theme = taken(put(BARE, key, value));
        expect(drawnMarks(theme), `${key} ${JSON.stringify(value)}`).toEqual({});
        expect(JSON.stringify([theme, themeVars(theme)]), key).not.toMatch(/example\.org|javascript|display|__proto__/);
      }
    for (const sizes of [
      [1, 2],
      [1, 2, 3, 4],
      [1, "2", 3],
      [1, Number.NaN, 3],
    ])
      expect(taken(put(BARE, "corners.sizes", sizes))).not.toHaveProperty("corners");
  });

  it("keeps a hollow or a stepped corner from eating the words it holds", () => {
    const wide = { sizes: [24, 24, 24] };
    expect(taken({ ...BARE, corners: { shape: "notch", ...wide }, buttons: { size: 16 } })).toMatchObject({ corners: { sizes: [6, 10, 16] }, buttons: { size: 7 } });
    expect(taken({ ...BARE, corners: { shape: "scoop", ...wide }, buttons: { size: 16 } })).toMatchObject({ corners: { sizes: [8, 14, 18] }, buttons: { size: 10 } });
    expect(taken({ ...BARE, corners: { shape: "round", ...wide }, buttons: { size: 16 } })).toMatchObject({ corners: wide, buttons: { size: 16 } });
    // (a shape said over the sizes of the window as it is)
    expect(drawingOf(undefined, { "corners.shape": "notch" })["corners.sizes"]).toEqual([6, 10, 16]);
  });

  it("brings a number within its bounds", () => {
    for (const [key, [from, to]] of Object.entries(NUMBERS))
      for (const [given, kept] of [
        [-1e9, from],
        [1e9, to],
      ])
        expect(readOwn(put({}, key, given)), key).toEqual({ [key]: kept });
    expect(readOwn({ corners: { sizes: [-4, 7.4, 400] } })).toEqual({ "corners.sizes": [0, 7, 24] });
  });

  it("keeps the dark's lights for the dark, and a lamp only where it reads", () => {
    expect(taken({ ...BARE, states: "bright" }).states).toBe("bright");
    expect(taken({ ...LIGHT, states: "bright" })).not.toHaveProperty("states");
    // (nor from a dress worn on the light, nor on light panels over a dark page)
    expect(drawnMarks(taken({ ...LIGHT, dress: "street" })).states).toBeUndefined();
    expect(taken({ ...(READY_MADE_FILES.grimoire as object), armariusTheme: 2, states: "bright" })).not.toHaveProperty("states");
    expect(taken(put(LIGHT, "marks.lamp", "#ffe9a0")).marks).toBeUndefined();
    for (const file of [...MADE, BARE]) {
      const vars = themeVars(taken({ ...file, buttons: { chosen: "lamp" } }));
      for (const ground of ["--bg", "--surface"]) expect(contrast(vars["--lamp"], vars[ground]), file.name as string).toBeGreaterThanOrEqual(4.5);
      expect(contrast(vars["--lamp-ink"], vars["--lamp"]), file.name as string).toBeGreaterThanOrEqual(4.5);
      expect(contrast(vars["--alarm-ink"], vars["--alarm"]), file.name as string).toBeGreaterThanOrEqual(4.5);
    }
  });
});

describe("a page and panels of two lights", () => {
  // Grimoire: a dark page, pale panels; what found them unreadable is the review of the format (session C9)
  const grimoire = READY_MADE_FILES.grimoire as { colors: Record<string, string>; marks?: object };
  const vars = (more: object) => themeVars(taken({ ...grimoire, armariusTheme: 2, ...more }));

  it("gives each its own second ink, lamp and alarm", () => {
    for (const glow of ["#ffffff", "#000000", "#c9a227", "#20160a"]) {
      const v = vars({ marks: { ...grimoire.marks, glow }, panels: { title: "ruled", frame: "box" }, buttons: { chosen: "lamp" } });
      expect(contrast(v["--second-ink"], v["--bg"])).toBeGreaterThanOrEqual(4.5);
      for (const name of ["--surface-second-ink", "--surface-lamp", "--alarm"]) expect(contrast(v[name], v["--surface"]), name).toBeGreaterThanOrEqual(4.5);
      for (const red of ["--alarm", "--surface-error-ink"]) expect(contrast(v["--alarm-ink"], v[red]), red).toBeGreaterThanOrEqual(4.5);
      expect(contrast(v["--surface-lamp-ink"], v["--surface-lamp"])).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("lights the open entry no more than its words allow", () => {
    for (const glow of ["#ffffff", "#000000", "#ff2bd6"]) {
      const v = vars({ marks: { glow }, column: { entries: "lamps" } });
      const lit = mix(v["--sidebar"], glow, Number.parseFloat(v["--lit"]) / 100);
      for (const ink of ["--sidebar-ink", "--sidebar-muted"]) expect(contrast(v[ink], lit), `${ink} under ${glow}`).toBeGreaterThanOrEqual(4.5);
    }
  });
});

describe("the stylesheet of a drawing", () => {
  const asked = [
    ...stylesheet()
      .replace(/\/\*[\s\S]*?\*\//g, "")
      .matchAll(DRAWN),
  ].map(([, name, value]) => ({ name, value }));

  it("draws every value there is, and asks for no other", () => {
    const drawn = new Set(asked.filter(({ value }) => value).map(({ name, value }) => `${name}=${value}`));
    const all = Object.entries(LISTS).flatMap(([key, of]) =>
      of.slice(1).map((value) => ({
        key,
        value,
        name: `${attribute(Object.keys(attributesOf(drawingOf(undefined, { [key]: value }), undefined, { own: true, light: true })).find((one) => one !== "drawn")!)}=${value}`,
      })),
    );
    // (two are numbers beside the corners, or a component's)
    const elsewhere = /^data-(?:corners-shape|buttons-corners|window-bar)=/;
    expect(all.map(({ name }) => name).filter((name) => !drawn.has(name) && !elsewhere.test(name))).toEqual([]);
    expect([...drawn].filter((one) => !/^data-(?:drawn|apart)=/.test(one) && !all.some(({ name }) => name === one))).toEqual([]);
  });

  it("draws the line under a cover's title closer where the window's letters are a size smaller, but in Arabic", () => {
    // (Omarchy's letters are all of one width: at 13 px nearly every line was cut on the wall. The
    // maintainer's choice, 31 December 2026: 13 px kept, the letters closer)
    const closer = rulesOf(stylesheet()).filter((rule) => /\.book-sub\b/.test(rule.selector) && "letter-spacing" in rule.decls);
    expect(closer.map((rule) => [rule.selector, rule.decls["letter-spacing"], rule.media ?? null])).toEqual([[':root[data-shape-size="small"]:not(:lang(ar)) .book-card .book-sub', "-0.045em", null]]);
    // Omarchy asks for it, no other dress does, and the line keeps the size it has everywhere
    expect(DRESSES.filter((dress) => attributesOf(SETS[dress], dress, { own: false, light: true }).shapeSize === "small")).toEqual(["tiles"]);
    expect(
      rulesOf(stylesheet())
        .filter((rule) => /\.book-sub$/.test(rule.selector) && "font-size" in rule.decls)
        .map((rule) => [rule.selector, rule.decls["font-size"]]),
    ).toEqual([[".book-sub", "var(--text-s)"]]);
  });

  it("names no dress", () => {
    expect(stylesheet()).not.toContain("data-dress");
    expect(ATTRIBUTES).not.toContain("dress");
  });
});
