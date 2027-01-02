// The five themes shipped beside light, dark and the terminal (session T, and "tiles" since): each is a file a theme is
// imported in, and does nothing an imported one could not; their scenes are drawn in colours the
// words read on, and draw nothing from elsewhere.

import { describe, expect, it } from "vitest";
import { READY_MADE_FILES, READY_MADE_ORDER, isReadyMade, readyMade } from "./readyMade";
import { SCENES, sceneColours, sceneLayer } from "./scenes";
import { contrast, drawnScene, facesOf, readThemeFile, themeGrounds, themeTextures, themeVars, type ThemeFile } from "./themes";
import { rulesOf, styleFiles } from "./testing/stylesheet";

/** A theme file as a person's own AI would write it, with something of each kind the format has. */
const OWN = {
  armariusTheme: 1,
  name: "Own",
  colors: {
    bg: "#120c24",
    surface: "#1d1538",
    surface2: "#2a1f4d",
    sidebar: "#0b0718",
    sidebarInk: "#f6f0ff",
    ink: "#f6f0ff",
    muted: "#c3b6e4",
    line: "#33275a",
    lineStrong: "#65509f",
    accent: "#ff7ac0",
    accentInk: "#2a0519",
  },
};
const own = (more: object): ThemeFile => {
  const read = readThemeFile({ ...OWN, ...more });
  if (!("theme" in read)) throw new Error("refused");
  return read.theme;
};
/** The picture of a scene, as it is written in the layer. */
const picture = (layer: string) => [...layer.matchAll(/url\("data:image\/svg\+xml,([^"]*)"\)/g)].map((m) => decodeURIComponent(m[1])).join("\n");

describe("the five themes ready made", () => {
  it("are five, each a file that would be imported as it is", () => {
    expect(READY_MADE_ORDER).toEqual(["printout", "neon", "lines", "tiles", "grimoire"]);
    for (const id of READY_MADE_ORDER) {
      const theme = readyMade(id);
      const file = READY_MADE_FILES[id] as Record<string, Record<string, unknown> | unknown>;
      // nothing in the file that the format drops: what it asks for is what is shown
      for (const key of ["colors", "scene", "marks", "shape", "shelf", "texture"] as const) {
        if (file[key]) expect(theme[key], `${id} ${key}`).toMatchObject(file[key] as object);
      }
      if (file.furniture) expect(theme.furniture, id).toBe(file.furniture);
      for (const key of ["dress", "paper"] as const) if (file[key]) expect(theme[key], `${id} ${key}`).toBe(file[key]);
      expect(theme.dark, id).toBe(file.dark);
      expect(theme.name, id).toBe(file.name);
    }
    expect(isReadyMade("neon")).toBe(true);
    expect(isReadyMade("oak")).toBe(false);
    expect(isReadyMade("toString")).toBe(false);
  });

  it("are drawn as their files say: no scene of theirs has to be softened", () => {
    const all = (scene: (theme: ThemeFile) => unknown) => Object.fromEntries(READY_MADE_ORDER.map((id) => [id, scene(readyMade(id))]));
    expect(all(drawnScene)).toEqual(all((theme) => theme.scene));
  });

  it("have no rule of their own in the stylesheet: what they are is in their files", () => {
    const named = styleFiles().flatMap((f) =>
      rulesOf(f.text)
        .filter((r) => READY_MADE_ORDER.some((id) => r.selector.includes(`[data-skin="${id}"]`)))
        .map((r) => `${f.name}:${r.line}`),
    );
    expect(named).toEqual([]);
  });

  it("take the user's accent and high contrast as any theme does", () => {
    // (the grimoire's own accent on its parchment gives way to the one chosen)
    expect(themeVars(readyMade("grimoire"))["--surface-accent"]).toBe("#1b665c");
    const blue = themeVars(readyMade("grimoire"), { accent: "blue" });
    expect(blue["--surface-accent"]).not.toBe("#1b665c");
    expect(contrast(blue["--surface-accent"], "#efe3c8")).toBeGreaterThanOrEqual(4.5);
    expect(themeVars(readyMade("neon"), { highContrast: true })["--ink"]).toBe("#ffffff");
  });
});

describe("a scene", () => {
  const scene = (kind: (typeof SCENES)[number]) => ({ kind, line: "#96266f", light: "#1c6673" });

  it("has its moon in the page's right margin, never behind words", () => {
    // (the faces of the moon are the sky's only filled shapes but its stars)
    const faces = [...picture(sceneLayer(scene("sky"), "#120c24")).matchAll(/<path d="M(\d+) [^"]*" fill="#/g)].map((m) => Number(m[1]));
    expect(faces).toHaveLength(5);
    // (the drawing is 1600 wide and hangs from the right; the margin is 40 points, 20 in a narrow window where it is drawn at 0.6)
    for (const x of faces) expect(x).toBeGreaterThan(1600 - 30);
  });

  it("is drawn from its three colours alone: every colour written in full, nothing see-through, nothing fetched", () => {
    for (const kind of SCENES) {
      const drawn = picture(sceneLayer(scene(kind), "#120c24"));
      expect(drawn, kind).toContain("<svg");
      expect(drawn, kind).not.toMatch(/opacity|filter|<image|href|<style|<script|rgba?\(|NaN|undefined/i);
      // what paints is a colour that is measured, a gradient between two of them, or nothing
      for (const [, , paint] of drawn.matchAll(/(fill|stroke|stop-color)="([^"]*)"/g)) expect(paint, kind).toMatch(/^(#[0-9a-f]{6}|url\(#[a-z]\)|none)$/);
      for (const colour of drawn.match(/#[0-9a-f]{6}\b/g) ?? []) expect(sceneColours(scene(kind), "#120c24"), kind).toContain(colour);
      expect(drawn.replace(/http:\/\/www\.w3\.org\/2000\/svg/g, ""), kind).not.toContain("http");
      // the same at every start, and light enough to be set on <html>
      expect(sceneLayer(scene(kind), "#120c24")).toBe(sceneLayer(scene(kind), "#120c24"));
      expect(sceneLayer(scene(kind), "#120c24").length, kind).toBeLessThan(300_000);
    }
  });

  it("goes toward the page's colour as far as the theme's words need, in a theme made by anyone", () => {
    for (const kind of SCENES) {
      const loud = own({ scene: { kind, line: "#ff2fa0", light: "#ffffff" } });
      const drawn = drawnScene(loud)!;
      expect(drawn.line, kind).not.toBe("#ff2fa0");
      for (const ground of themeGrounds(loud).page) for (const ink of [loud.colors.ink, loud.colors.muted]) expect(contrast(ink, ground), `${kind} ${ground}`).toBeGreaterThanOrEqual(4.5);
      // and what is drawn is what was measured
      const painted = picture(themeTextures(loud)["--bg-texture"]).match(/#[0-9a-f]{6}\b/g) ?? [];
      expect(painted.length).toBeGreaterThan(0);
      for (const colour of painted) expect(themeGrounds(loud).page).toContain(colour);
    }
  });
});

describe("what the format gained for them", () => {
  it("is read from anyone's file, as far as it is understood", () => {
    const theme = own({ furniture: "light", scene: { kind: "sky", line: "#5A4A4C" }, marks: { prompt: true, glow: "#FF4FAE", more: 1 }, shape: { titles: "garamond", text: "hyperlegible" } });
    expect(theme).toMatchObject({ furniture: "light", scene: { kind: "sky", line: "#5a4a4c", light: "#5a4a4c" }, marks: { prompt: true, glow: "#ff4fae" } });
    expect(theme.marks).not.toHaveProperty("more");
    expect(facesOf(theme)).toEqual(["Atkinson Hyperlegible Next", "EB Garamond"]);
    expect(themeVars(theme)["--glow"]).toBe("#ff4fae");
    expect(themeVars(theme)["--font-title"]).toContain("EB Garamond");
    // a theme kept is read again at every start: what was read is read the same
    expect(readThemeFile(JSON.parse(JSON.stringify(theme)))).toEqual({ theme });
  });

  it("has the system draw a panel's rounds and lists for that panel, pale paper in a dark theme", () => {
    expect(readyMade("grimoire").dark).toBe(true);
    expect(themeVars(readyMade("grimoire"))["--surface-scheme"]).toBe("light");
    expect(themeVars(readyMade("neon"))["--surface-scheme"]).toBe("dark");
    expect(themeVars(readyMade("printout"))["--surface-scheme"]).toBe("light");
    const panels = styleFiles()
      .flatMap((sheet) => rulesOf(sheet.text))
      .filter((rule) => rule.decls["color-scheme"] === "var(--surface-scheme)");
    expect(panels).toHaveLength(1);
    expect(panels[0].selector).toContain(".panel,");
  });

  it("drops what it does not know", () => {
    const theme = own({ furniture: "wood", scene: { kind: "url(x)", line: "#112233" }, marks: { prompt: "yes", glow: "red" } });
    expect(theme.furniture).toBeUndefined();
    expect(theme).not.toHaveProperty("scene");
    expect(theme).not.toHaveProperty("marks");
    expect(own({ scene: { kind: "sky", line: "url(x)" } })).not.toHaveProperty("scene");
    // a bookcase is wooden, whatever else is asked
    expect(own({ bookcase: true, furniture: "light" }).furniture).toBe("wood");
  });

  it("has a second column only when its words can be read on it", () => {
    const [sidebar, sidebarInk] = ["#0B0C05", "#FCEE0A"];
    expect(own({ darkColumn: { sidebar, sidebarInk } }).darkColumn).toEqual({ sidebar: "#0b0c05", sidebarInk: "#fcee0a" });
    for (const darkColumn of [{ sidebar }, { sidebar, sidebarInk: "#333333" }, { sidebar: "url(x)", sidebarInk }, "yes"]) expect(own({ darkColumn })).not.toHaveProperty("darkColumn");
    expect(own({ dress: "url(x)", paper: "pink" })).not.toHaveProperty("dress");
    expect(own({ paper: "pink" })).not.toHaveProperty("paper");
    expect(own({ paper: "night" }).paper).toBe("night");
  });
});
