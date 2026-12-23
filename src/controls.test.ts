// One look, the bookcase included (session 61): the four kinds of buttons of session 48 (the main one in
// the accent, a choice of two to four on one track, the chip that opens a menu on the tint, the quiet
// one) are drawn by their own rules in `04-controls.css`, for every theme at once. A rule that draws
// one of them (its ground, its edge, its shadow) on a bookcase anywhere else, or for one theme, one
// material or one back, is a second look: this test fails on it, so that a theme added later gets
// the four kinds without a rule of its own. The inks they take are `readable.test.ts`'s.

import { describe, expect, it } from "vitest";
import { isDrawn } from "./testing/drawn";
import { rulesOf, styleFiles } from "./testing/stylesheet";

/** The classes of the four kinds: the main one, the quiet one, the chip, and the row of chips that is a track. */
const KINDS = ["primary", "secondary", "chip", "chips"];
/** What draws a control: its ground, its edge, its shadow. (Its inks are measured by `readable.test.ts`.) */
const DRAWS = /^(background(-color|-image)?|border(-[\w-]+)?|box-shadow|outline(-[\w-]+)?)$/;
/** A selector that holds on a bookcase only, or on one theme, one material, one back, one value of a drawing. */
const isThemed = (selector: string) => /\[data-(skin|furniture|back)/.test(selector) || isDrawn(selector);
/** A rule of the plain themes only (the sheet's values of a kind): it is not drawn on a bookcase. */
const PLAIN = /:root:not\(\[data-skin\]\)/;
/** The one file where the kinds are drawn. */
const KINDS_FILE = "04-controls.css";

/** Split at the commas outside brackets. */
function split(s: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let from = 0;
  for (let i = 0; i < s.length; i++) {
    if (s[i] === "(") depth++;
    else if (s[i] === ")") depth--;
    else if (s[i] === "," && !depth) {
      out.push(s.slice(from, i).trim());
      from = i + 1;
    }
  }
  out.push(s.slice(from).trim());
  return out;
}

/** `s` with every `:name(…)` of these names taken out, brackets and all. */
function without(s: string, names: string[]): string {
  let out = s;
  for (;;) {
    const found = new RegExp(`:(${names.join("|")})\\(`).exec(out);
    if (!found) return out;
    let depth = 1;
    let j = found.index + found[0].length;
    for (; j < out.length && depth; j++) depth += out[j] === "(" ? 1 : out[j] === ")" ? -1 : 0;
    out = out.slice(0, found.index) + out.slice(j);
  }
}

/** A selector's alternatives, an `:is()` or `:where()` list of several opened into one alternative each. */
function alternatives(selector: string): string[] {
  return split(selector).flatMap((alt) => {
    for (const list of alt.matchAll(/:(is|where)\(/g)) {
      let depth = 1;
      let j = list.index + list[0].length;
      for (; j < alt.length && depth; j++) depth += alt[j] === "(" ? 1 : alt[j] === ")" ? -1 : 0;
      const inside = split(alt.slice(list.index + list[0].length, j - 1));
      if (inside.length > 1) return inside.flatMap((part) => alternatives(alt.slice(0, list.index) + part + alt.slice(j)));
    }
    return [alt];
  });
}

/** The kind of control an alternative draws: its last step's, unless it draws a mark inside it (`::before`). */
function kindOf(alt: string): string | null {
  const plain = without(alt, ["not", "has", "where"]).trim();
  const last = plain.split(/\s*[>+~]\s*|\s+/).pop() ?? "";
  if (last.includes("::")) return null;
  const classes = [...last.matchAll(/\.([\w-]+)/g)].map((m) => m[1]);
  return KINDS.find((kind) => classes.includes(kind)) ?? null;
}

/** Each rule that draws one of the four kinds on a bookcase outside its own rules, said with its file and line. */
export function secondLooks(files: { name: string; text: string }[]): string[] {
  const out: string[] = [];
  for (const { name, text } of files) {
    for (const rule of rulesOf(text)) {
      if (!Object.keys(rule.decls).some((d) => DRAWS.test(d))) continue;
      for (const alt of alternatives(rule.selector)) {
        if (!isThemed(alt) || PLAIN.test(alt)) continue;
        const kind = kindOf(alt);
        if (!kind) continue;
        // the kinds' file may give a kind its ground on every bookcase at once (the tint is the bookcase's
        // own), never another edge or shadow, and never for one theme, one material or one back
        const forOne = /\[data-skin=|\[data-furniture|\[data-back/.test(alt);
        const groundOnly = Object.keys(rule.decls).every((d) => !DRAWS.test(d) || /^background(-color)?$/.test(d));
        if (name === KINDS_FILE && !forOne && groundOnly) continue;
        out.push(`${name}:${rule.line} ${rule.selector} (the ${kind})`);
      }
    }
  }
  return out;
}

describe("the four kinds of buttons", () => {
  const files = styleFiles();

  it("are drawn by their own rules on a bookcase, as in the plain themes", () => {
    expect(secondLooks(files)).toEqual([]);
  });

  it("finds a kind drawn a second way on a bookcase, as 0.9.0's chips edged in a line were", () => {
    const old = [
      // 0.9.0: every chip of a bookcase had its line, where the plain themes' have none
      { name: KINDS_FILE, text: ':root[data-skin] .chip:not([aria-pressed="true"], [aria-checked="true"]) {\n  border-color: var(--line-strong);\n}\n' },
      // the track's ground for one theme alone
      { name: KINDS_FILE, text: ':root[data-skin="oak"] .chips[role="radiogroup"] {\n  background: #a0805a;\n}\n' },
      // a book's page drawing its main button navy on the wood, in its own file
      { name: "10-book.css", text: ':root[data-furniture="wood"] .book-page .primary {\n  background: #1f2a44;\n}\n' },
      // an :is() list on a bookcase that draws a quiet button among other things
      { name: "16-dialogs.css", text: ":where(:root[data-skin]) :is(.panel, .secondary) {\n  box-shadow: var(--shadow-small);\n}\n" },
      // what is not a second look: the inks of a panel, a mark inside a chip, the plain themes' own values
      {
        name: "14-design.css",
        text: ":where(:root[data-skin]) :is(.chip, .pill) {\n  --ink: var(--surface-ink);\n  color: var(--ink);\n}\n:root[data-skin] .chip::before {\n  background: red;\n}\n:root:not([data-skin]) .chip {\n  background: red;\n}\n",
      },
    ];
    expect(secondLooks(old).map((s) => s.split(" ")[0])).toEqual([`${KINDS_FILE}:1`, `${KINDS_FILE}:1`, "10-book.css:1", "16-dialogs.css:1"]);
  });

  it("draws the track on a bookcase too, and the main button in the accent everywhere", () => {
    const rules = files.filter((f) => f.name === KINDS_FILE).flatMap((f) => rulesOf(f.text));
    const track = rules.filter((r) => r.selector.includes('.chips[role="radiogroup"]') && !PLAIN.test(r.selector) && (r.decls.background ?? r.decls["background-color"]));
    expect(track.length).toBeGreaterThan(0);
    const primary = rules.find((r) => r.selector === ".primary");
    expect(primary?.decls.background).toMatch(/accent/);
    // no rule of the plain themes alone draws the main button or the quiet one: they are one rule for every theme
    expect(rules.filter((r) => PLAIN.test(r.selector) && /\.(primary|secondary)\b/.test(r.selector)).map((r) => r.selector)).toEqual([]);
  });

  it("open what folds by the application's own sign, not the browser's triangle", () => {
    const rules = files.flatMap((f) => rulesOf(f.text));
    const one = (selector: string) => rules.find((r) => r.selector === selector && !r.media)?.decls ?? {};
    expect(one("summary")["list-style"]).toBe("none");
    expect(one("summary::-webkit-details-marker").display).toBe("none");
    // the signs the wall's groups fold by (GroupedWall.tsx): ▸, ◂ right to left, ▾ open
    expect(one("summary::before").content).toBe('"\\25b8"');
    expect(one('[dir="rtl"] summary::before').content).toBe('"\\25c2"');
    expect(one("details[open] > summary::before").content).toBe('"\\25be"');
    // and no summary draws a triangle of its own
    expect(
      rules.filter((r) => /summary/.test(r.selector) && /list-style|details-marker/.test(JSON.stringify(r)) && !/^summary(::-webkit-details-marker)?$/.test(r.selector)).map((r) => r.selector),
    ).toEqual([]);
  });
});
