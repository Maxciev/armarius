// One light for the whole bookcase (session W): it comes from the upper left, so every shadow falls
// to the right and down, and what faces the light is lighter than what does not. Read in the
// stylesheet itself: a shadow added against the light, or one drawn beside the named ones, fails here.

import { readFileSync, readdirSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { isDrawn } from "./testing/drawn";

const folder = new URL("./styles/", import.meta.url);

interface Rule {
  file: string;
  selector: string;
  body: string;
}

/** Every rule of the stylesheets, those inside an @media with the others. */
const RULES: Rule[] = readdirSync(folder).flatMap((file) => {
  const css = readFileSync(new URL(file, folder), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => ({ file, selector: selector.trim().replace(/\s+/g, " "), body }));
});

/** A list cut at its commas, those inside brackets left alone. */
function cut(list: string): string[] {
  const parts = [""];
  let depth = 0;
  for (const c of list) {
    if (c === "(") depth++;
    if (c === ")") depth--;
    if (c === "," && depth === 0) parts.push("");
    else parts[parts.length - 1] += c;
  }
  return parts.map((part) => part.trim().replace(/\s+/g, " "));
}

/** A shadow's fall, across and down, in pixels, where the light is not mirrored; null for a ring or a glow (it falls nowhere). */
function fall(shadow: string): [number, number] | null {
  const plain = shadow.replace(/calc\(var\(--dir, 1\) \* (-?[\d.]+px)\)/g, "$1").replace(/^inset /, "");
  const lengths = /^(-?[\d.]+)(?:px)? (-?[\d.]+)(?:px)?(?= |$)/.exec(plain);
  if (!lengths) throw new Error(`a shadow this test cannot read: ${shadow}`);
  const [x, y] = [Number(lengths[1]), Number(lengths[2])];
  return x === 0 && y === 0 ? null : [x, y];
}

const declared = (body: string, name: RegExp) => [...body.matchAll(new RegExp(`(?:^|;)\\s*(${name.source})\\s*:\\s*([^;]+)`, "g"))].map(([, property, value]) => ({ property, value }));

/** A step of a movement ("40%") written in a drawing's own stylesheet: its selector does not name the value. */
const stepOfDress = (rule: Rule) => /^2\d-/.test(rule.file) && /^(\d+%|from|to)$/.test(rule.selector.trim());
/** Whether a rule is drawn on a bookcase of wood or of metal: not those of a plain theme, of paper, of a line of light, of the terminal, nor a piece of a theme's drawing. */
const onBookcase = (rule: Rule) => !stepOfDress(rule) && !isDrawn(rule.selector) && !/:not\(\[data-skin\]\)|data-furniture="(?:paper|screen|light)"|data-skin="terminal"/.test(rule.selector);
const isBookcases = (rule: Rule) => /data-furniture="wood"/.test(rule.selector);

describe("one light for the whole bookcase", () => {
  const named = RULES.filter(isBookcases).flatMap((rule) => declared(rule.body, /--shadow[a-z-]*/));

  it("gives a bookcase every named shadow of the stylesheet, falling the same way", () => {
    const all = new Set(RULES.filter((rule) => rule.file === "01-values.css").flatMap((rule) => declared(rule.body, /--shadow[a-z-]*/).map((d) => d.property)));
    all.delete("--shadow-sheet"); // the plain themes' page alone: a bookcase has no sheet
    expect(new Set(named.map((d) => d.property))).toEqual(all);
    for (const { property, value } of named)
      for (const shadow of cut(value)) {
        const [x, y] = fall(shadow)!;
        expect(x / y, `${property}: ${shadow}`).toBeCloseTo(3 / 4, 2);
        // (mirrored with the bookcase where the page runs from right to left)
        expect(shadow, property).toContain("var(--dir, 1)");
      }
  });

  it("lets no shadow drawn on a bookcase fall against the light", () => {
    const wrong: string[] = [];
    let read = 0;
    for (const rule of RULES.filter(onBookcase))
      for (const { value } of declared(rule.body, /box-shadow/))
        // (a value only a theme's drawing sets, `var(--chip-glow, none)`: a bookcase has what is written beside it)
        for (const shadow of cut(value.replace(/^var\(--[a-z-]+, (.+)\)$/, "$1"))) {
          if (/^(?:none|var\(--shadow[a-z-]*\))$/.test(shadow)) continue;
          read++;
          // an edge drawn inside a thing (a mark at its side) is no shadow
          const way = shadow.startsWith("inset ") ? null : fall(shadow);
          if (way && (way[0] < 0 || way[1] < 0 || (way[0] === 0 && /rgba?\(0/.test(shadow)))) wrong.push(`${rule.file} ${rule.selector}: ${shadow}`);
        }
    expect(read).toBeGreaterThan(5);
    expect(wrong).toEqual([]);
  });

  /** How far a face's shade goes, to black (negative) or to white, at each stop of its first gradient that crosses it. */
  const shades = (selector: RegExp, gradient: RegExp) =>
    RULES.filter((rule) => onBookcase(rule) && selector.test(rule.selector) && /background/.test(rule.body)).map((rule) => {
      const layer = cut(declared(rule.body, /background/)[0].value).find((l) => gradient.test(l))!;
      const stops = [...layer.matchAll(/rgba\((\d+), \d+, \d+, ([\d.]+)\)/g)].map(([, white, alpha]) => (white === "0" ? -1 : 1) * Number(alpha));
      return { selector: rule.selector, mean: stops.reduce((sum, s) => sum + s, 0) / stops.length, stops };
    });

  it("shades the faces turned away from it, and lights those turned to it", () => {
    const uprights = /^:root\[data-furniture="(?:wood|metal)"\] \.cover-grid\.shelves::/;
    const column = shades(new RegExp(`${uprights.source}before`), /^linear-gradient\( ?to right/);
    const right = shades(new RegExp(`${uprights.source}after`), /^linear-gradient\( ?to left/);
    expect(column).toHaveLength(2);
    expect(right).toHaveLength(2);
    // the column's inner face looks right: in shade from one edge to the other; the right upright's looks at the light
    for (const { selector, stops } of column) expect(Math.max(...stops), selector).toBeLessThan(0);
    for (const { selector, stops } of right) expect(Math.max(...stops), selector).toBeGreaterThan(0.1);
    // the shelves: the end by the column in its shadow, the other hardly; their front lit above, dark below
    for (const { selector, stops } of shades(/\.cover-grid\.shelves \.cover-row::before$/, /^linear-gradient\( ?to right/)) expect(stops[0], selector).toBeLessThan(2 * stops[stops.length - 1]);
    for (const { selector, stops } of shades(/\.cover-grid\.shelves \.cover-row::before$/, /^linear-gradient\( ?to bottom, rgba\(255/)) {
      expect(stops[0], selector).toBeGreaterThan(0);
      expect(stops[stops.length - 1], selector).toBeLessThan(0);
    }
  });
});
