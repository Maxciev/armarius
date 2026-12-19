// The look's named values (session 48, "the sheet"): every ink of the plain themes reads at 4.5 to 1
// on every ground it may stand on, in light and in dark, with each accent; and the three grounds,
// the desk, the sheet and its tint, are told apart. Read from the stylesheet itself
// (`styles/01-values.css`, `02-base.css`, `14-design.css`): a value changed there is measured here.

import { describe, expect, it } from "vitest";
import { stylesheet } from "./testing/stylesheet";
import { contrast, mix } from "./themes";

const css = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");

/** The custom properties of the blocks whose selector is exactly this one, outside any media query, in order. */
function block(selector: string): Record<string, string> {
  const out: Record<string, string> = {};
  // (a block at the top level: its selector at the start of a line)
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  for (const match of css.matchAll(new RegExp(`^${escaped}\\s*\\{([^}]*)\\}`, "gm"))) {
    for (const [, name, value] of match[1].matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) out[name] = value.trim();
  }
  return out;
}

const LIGHT = block(":root");
const DARK = { ...LIGHT, ...block(':root[data-theme="dark"]') };
const ACCENTS = ["blue", "burgundy", "amber", "violet", "teal", "graphite"];

/** The named values of a plain theme, an accent chosen or not. */
function theme(dark: boolean, accent?: string): Record<string, string> {
  const base = dark ? DARK : LIGHT;
  if (!accent) return base;
  return { ...base, ...block(`:root[data-accent="${accent}"]`), ...(dark ? block(`:root[data-theme="dark"][data-accent="${accent}"]`) : {}) };
}

/** The grounds words stand on: the sheet, the desk, the tint, the stronger tint, a track or a chip (the ink at 8 % over the sheet or the tint). */
function grounds(v: Record<string, string>): Record<string, string> {
  return {
    sheet: v["--bg"],
    desk: v["--sidebar"],
    tint: v["--surface"],
    "tint strong": v["--surface-2"],
    "track on the sheet": mix(v["--bg"], v["--ink"], 0.08),
    "track on the tint": mix(v["--surface"], v["--ink"], 0.08),
  };
}

const VARIANTS = [false, true].flatMap((dark) => [undefined, ...ACCENTS].map((accent) => ({ dark, accent, name: `${dark ? "dark" : "light"}${accent ? ` ${accent}` : ""}` })));

describe("the look's named values", () => {
  it("are colours, in light and in dark", () => {
    for (const v of [LIGHT, DARK]) {
      for (const name of ["--bg", "--sidebar", "--surface", "--surface-2", "--ink", "--muted", "--accent", "--accent-ink"]) expect(v[name], name).toMatch(/^#[0-9a-f]{6}$/i);
    }
  });

  it("every small text reads at 4.5 to 1 on every ground, in light and in dark, with each accent", () => {
    const misses: string[] = [];
    for (const { dark, accent, name } of VARIANTS) {
      const v = theme(dark, accent);
      for (const [ground, colour] of Object.entries(grounds(v))) {
        for (const ink of ["--ink", "--muted", "--accent"]) {
          const ratio = contrast(v[ink], colour);
          if (ratio < 4.5) misses.push(`${name}: ${ink} on the ${ground} ${ratio.toFixed(2)}`);
        }
      }
      const main = contrast(v["--accent-ink"], v["--accent"]);
      if (main < 4.5) misses.push(`${name}: the main button's words ${main.toFixed(2)}`);
    }
    expect(misses).toEqual([]);
  });

  it("tells the desk, the sheet and its tint apart without a line", () => {
    // the sheet stands out of the desk, the tint out of the sheet, by their tones alone (before
    // session 48 the light page stood out of its column by 1.10, its cards out of it by 1.13, with
    // a line round each card); in the dark a difference of tone is seen at a smaller ratio
    expect(contrast(LIGHT["--bg"], LIGHT["--sidebar"])).toBeGreaterThanOrEqual(1.25);
    expect(contrast(LIGHT["--bg"], LIGHT["--surface"])).toBeGreaterThanOrEqual(1.1);
    expect(contrast(DARK["--bg"], DARK["--sidebar"])).toBeGreaterThanOrEqual(1.1);
    expect(contrast(DARK["--bg"], DARK["--surface"])).toBeGreaterThanOrEqual(1.1);
  });
});
