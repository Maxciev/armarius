import { describe, expect, it } from "vitest";
import {
  BUILT_IN,
  BUILT_IN_ORDER,
  COLUMN_ORDER,
  COLUMNS,
  LEATHER_ORDER,
  PAINT_ORDER,
  TERMINAL,
  WALLPAPER_ORDER,
  composeTheme,
  contrast,
  readingOn,
  isBack,
  readThemeFile,
  shapeVars,
  themePrompt,
  themeGrounds,
  themeTextures,
  themeVars,
} from "./themes";

// the first theme made by another AI from the prompt: a cyberpunk one
const NIGHT_CITY = {
  armariusTheme: 1,
  name: "Night City 2077",
  dark: true,
  colors: {
    bg: "#0b0d12",
    surface: "#12161f",
    surface2: "#1a202c",
    sidebar: "#08090d",
    sidebarInk: "#e2ecf4",
    ink: "#e8f1f8",
    muted: "#8b9bb0",
    line: "#1f2735",
    lineStrong: "#354359",
    accent: "#00f0ff",
    accentInk: "#050a0f",
  },
  texture: { sidebar: "brushed", sidebarGrain: "#141822", page: "brushed", pageGrain: "#151a24" },
  shelf: { top: "#1f2633", front: "#12161e", edge: "#00f0ff" },
};

describe("Armarius's own themes", () => {
  it("are all readable by the rules every imported theme must meet", () => {
    for (const id of BUILT_IN_ORDER) {
      const read = readThemeFile(BUILT_IN[id]);
      expect(read, id).toHaveProperty("theme");
    }
    expect(readThemeFile(TERMINAL), "terminal").toHaveProperty("theme");
  });

  it("line a wooden bookcase's back with leather, and keep the panels in the wood", () => {
    const english = composeTheme("oak", "green");
    expect(english.colors.bg).toBe("#1d3027");
    // the panels are dark oak, not leather
    expect(english.colors.surface).not.toBe(english.colors.bg);
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(english.colors.surface.slice(i, i + 2), 16));
    expect(r).toBeGreaterThan(g);
    expect(g).toBeGreaterThan(b);
    // dark text on the wood, light text on the leather
    expect(english.colors.surfaceInk).toBe("#22180e");
    expect(contrast(english.colors.ink, english.colors.bg)).toBeGreaterThanOrEqual(7);
    expect(themeVars(english)["--surface-ink"]).toBe("#22180e");
  });

  it("strengthen each text toward black or white by what it stands on", () => {
    const vars = themeVars(composeTheme("birch", "navy"), { highContrast: true });
    expect(vars["--ink"]).toBe("#ffffff"); // on the leather
    expect(vars["--sidebar-ink"]).toBe("#000000"); // on the birch
    expect(vars["--surface-ink"]).toBe("#000000"); // on the birch panels
  });

  it("set the colours and the shelves; the textures come apart", () => {
    const vars = themeVars(BUILT_IN.oak);
    expect(vars["--sidebar"]).toBe("#d8b98d");
    expect(vars["--shelf-front"]).toMatch(/^#[0-9a-f]{6}$/);
    expect(vars).not.toHaveProperty("--sidebar-texture");
    // (no canvas here: a texture is then simply left out)
    expect(themeTextures(BUILT_IN.oak)).toMatchObject({ "--sidebar-texture": "none", "--bg-texture": "none" });
    expect(themeTextures(BUILT_IN.ebony)["--bg-texture"]).toBe("none");
  });

  it("make a bookcase of the wooden ones", () => {
    expect(BUILT_IN_ORDER.filter((id) => BUILT_IN[id].bookcase)).toEqual(["oak", "birch", "cherry", "walnut", "english", "ebony"]);
    expect(BUILT_IN.steel.furniture).toBe("metal");
    expect(BUILT_IN.paper.furniture).toBe("paper");
  });

  it("compose a readable theme from every column and every back", () => {
    for (const column of COLUMN_ORDER) {
      for (const back of [
        "same",
        ...LEATHER_ORDER,
        ...PAINT_ORDER.map((p) => `paint-${p}` as const),
        ...WALLPAPER_ORDER.map((w) => `wall-${w}` as const),
        "paint-#ffff00",
        "paint-#808080",
        "paint-#c06040",
        "paint-#0000ff",
      ] as const) {
        if (back !== "same" && COLUMNS[column].family !== "wood") continue;
        const read = readThemeFile(composeTheme(column, back));
        expect(read, `${column} + ${back}`).toHaveProperty("theme");
      }
    }
  });

  it("hang one's own wallpaper: its tile repeated, or the picture once over the whole back", () => {
    expect(isBack("wall-own")).toBe(true);
    expect(isBack("wall-own-mx64fkugih")).toBe(true);
    expect(isBack("wall-own-../x")).toBe(false);
    const tiled = composeTheme("oak", "wall-own-abc", "x", { url: "blob:tile", width: 225, average: "#31392c" });
    expect(readThemeFile(tiled)).toHaveProperty("theme");
    expect(themeTextures(tiled)["--bg-texture"]).toBe('url("blob:tile") 0 0 / 225px auto');
    const once = composeTheme("oak", "wall-own-abc", "x", { url: "blob:picture", width: 0, average: "#31392c", cover: true });
    expect(themeTextures(once)["--bg-texture"]).toBe('url("blob:picture") center / cover no-repeat');
    // its image is read a moment after its colour: nothing is drawn until then, the text already reads
    const waiting = composeTheme("oak", "wall-own-abc", "x", { url: "", width: 225, average: "#31392c" });
    expect(themeTextures(waiting)["--bg-texture"]).toBe("none");
    expect(contrast(waiting.colors.ink, waiting.colors.bg)).toBeGreaterThanOrEqual(7);
  });

  it("give way to the accent and the contrast the user chose", () => {
    expect(themeVars(BUILT_IN.walnut, { accent: "blue" })["--accent"]).toBe("#82b6ee");
    // on the oak's mid tone the blue is darkened as much as words in it need, on the flat colour
    // and on the grain's darkest and lightest (readable.test.ts, grain.test.ts)
    const blue = themeVars(BUILT_IN.oak, { accent: "blue" })["--accent"];
    expect(blue).toBe(readingOn("#1f5fa8", 4.5, ...themeGrounds(BUILT_IN.oak).page));
    for (const ground of themeGrounds(BUILT_IN.oak).page) expect(contrast(blue, ground)).toBeGreaterThanOrEqual(4.5);
    const strong = themeVars(BUILT_IN.walnut, { highContrast: true });
    expect(strong["--ink"]).toBe("#ffffff");
    expect(contrast(strong["--muted"], BUILT_IN.walnut.colors.bg)).toBeGreaterThan(contrast(BUILT_IN.walnut.colors.muted, BUILT_IN.walnut.colors.bg));
  });

  it("give the logo an accent that reads on the column, whatever the back and the accent chosen", () => {
    // light oak with a dark wallpaper: the theme's accent is a gold for the back, lost on the oak
    const floral = composeTheme("oak", "wall-floral");
    expect(contrast(floral.colors.accent, floral.colors.sidebar)).toBeLessThan(3);
    for (const column of COLUMN_ORDER) {
      for (const back of ["same", ...LEATHER_ORDER, ...WALLPAPER_ORDER.map((w) => `wall-${w}` as const)] as const) {
        if (back !== "same" && COLUMNS[column].family !== "wood") continue;
        const theme = composeTheme(column, back);
        for (const accent of [undefined, "blue", "burgundy", "amber", "violet", "teal", "graphite"]) {
          const vars = themeVars(theme, { accent });
          expect(contrast(vars["--sidebar-accent"], theme.colors.sidebar), `${column} + ${back} + ${accent}`).toBeGreaterThanOrEqual(3);
        }
      }
    }
    // where the accent already reads on the column and its grain, it is kept
    expect(themeVars(BUILT_IN.ebony)["--sidebar-accent"]).toBe(themeVars(BUILT_IN.ebony)["--accent"]);
  });
});

describe("importing a theme", () => {
  it("takes a good file, whatever it declares, by what its colours are", () => {
    const read = readThemeFile({ ...NIGHT_CITY, dark: false });
    if (!("theme" in read)) throw new Error("refused");
    expect(read.theme.name).toBe("Night City 2077");
    expect(read.theme.dark).toBe(true);
    expect(read.theme.texture?.sidebar).toBe("brushed");
    expect(read.theme.bookcase).toBe(false);
    const shelved = readThemeFile({ ...NIGHT_CITY, bookcase: true });
    expect("theme" in shelved && shelved.theme.bookcase).toBe(true);
  });

  it("refuses text that cannot be read, and says which", () => {
    const read = readThemeFile({ ...NIGHT_CITY, colors: { ...NIGHT_CITY.colors, muted: "#2a3140", accentInk: "#00c8d8" } });
    expect(read).toEqual({
      problems: [
        { kind: "contrast", check: "muted", ratio: expect.any(Number), min: 4.5 },
        { kind: "contrast", check: "accentInk", ratio: expect.any(Number), min: 4.5 },
      ],
    });
  });

  it("refuses what is not a theme, and keeps nothing but colours", () => {
    expect(readThemeFile({ name: "x" })).toHaveProperty("problems");
    expect(readThemeFile({ ...NIGHT_CITY, colors: { ...NIGHT_CITY.colors, bg: "url(https://example.org/x.png)" } })).toHaveProperty("problems");
    const read = readThemeFile({ ...NIGHT_CITY, texture: { sidebar: "javascript:alert(1)", sidebarGrain: "red" }, extra: "<script>" });
    if (!("theme" in read)) throw new Error("refused");
    expect(read.theme.texture?.sidebar).toBe("none");
    expect(JSON.stringify(read.theme)).not.toContain("script");
  });

  it("takes a shape, as far as it is understood, and sets the named values with it", () => {
    const read = readThemeFile({ ...NIGHT_CITY, shape: { radius: [0, 2, 99], text: "mono", titles: "url(x)", size: 40 } });
    if (!("theme" in read)) throw new Error("refused");
    expect(read.theme.shape).toEqual({ radius: [0, 2, 24], text: "mono" });
    const vars = themeVars(read.theme);
    expect(vars["--radius-s"]).toBe("0px");
    expect(vars["--radius-l"]).toBe("24px");
    expect(vars["--font-ui"]).toContain("monospace");
    expect(vars["--font-title"]).toBeUndefined();
    // no shape, or one not understood: the stylesheet's own values
    expect(shapeVars(undefined)).toEqual({});
    const odd = readThemeFile({ ...NIGHT_CITY, shape: { radius: [1, 2], text: "comic" } });
    expect("theme" in odd && odd.theme.shape).toBeUndefined();
    expect(Object.keys(themeVars(BUILT_IN.oak)).some((name) => name.startsWith("--radius") || name.startsWith("--font"))).toBe(false);
  });

  it("gives the AI the user's own words", () => {
    expect(themePrompt("a rosewood desk")).toContain("The theme I want: a rosewood desk");
  });
});
