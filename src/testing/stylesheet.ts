// The stylesheet as the tests read it: every file of `src/styles/`, in the order `index.css`
// imports them, which is the order the window reads them in.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const STYLES = resolve(__dirname, "../styles");

/** The files of the stylesheet, each with its text, in the order they are read. */
export function styleFiles(): { name: string; text: string }[] {
  const index = readFileSync(resolve(STYLES, "index.css"), "utf8");
  const names = [...index.matchAll(/^@import "\.\/([^"]+)";\r?$/gm)].map((match) => match[1]);
  if (!names.length) throw new Error("src/styles/index.css imports nothing");
  return names.map((name) => ({ name, text: readFileSync(resolve(STYLES, name), "utf8") }));
}

/** The whole stylesheet, its files one after the other. */
export function stylesheet(): string {
  return styleFiles()
    .map((file) => file.text)
    .join("\n");
}

// ---------------------------------------------------------------- its blocks

export interface Rule {
  selector: string;
  decls: Record<string, string>;
  line: number;
  /** The media query it sits in, if any. */
  media?: string;
}

/** Every block of a stylesheet with its declarations, those inside a media query included. */
export function rulesOf(text: string): Rule[] {
  const css = text.replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
  const rules: Rule[] = [];
  const walk = (from: number, to: number, media?: string) => {
    let start = from;
    for (let i = from; i < to; i++) {
      if (css[i] === ";" && css.slice(start, i).trim().startsWith("@")) {
        start = i + 1;
        continue;
      }
      if (css[i] !== "{") continue;
      // the block's end
      let depth = 1;
      let j = i + 1;
      for (; j < to && depth; j++) depth += css[j] === "{" ? 1 : css[j] === "}" ? -1 : 0;
      const head = css.slice(start, i).trim();
      const body = css.slice(i + 1, j - 1);
      const line = css.slice(0, i).split("\n").length;
      if (head.startsWith("@media") || head.startsWith("@supports") || head.startsWith("@container")) walk(i + 1, j - 1, head);
      else if (!head.startsWith("@")) {
        const decls: Record<string, string> = {};
        for (const part of body.split(";")) {
          const colon = part.indexOf(":");
          if (colon > 0) decls[part.slice(0, colon).trim()] = part.slice(colon + 1).trim();
        }
        rules.push({ selector: head.replace(/\s+/g, " "), decls, line, media });
      }
      start = j;
      i = j - 1;
    }
  };
  walk(0, css.length);
  return rules;
}

// ---------------------------------------------------------------- what wins

/** The parts of a list at its top commas (those inside brackets are left alone). */
function parts(list: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let from = 0;
  for (let i = 0; i < list.length; i++) {
    if ("([".includes(list[i])) depth++;
    else if (")]".includes(list[i])) depth--;
    else if (list[i] === "," && !depth) {
      out.push(list.slice(from, i).trim());
      from = i + 1;
    }
  }
  return [...out, list.slice(from).trim()];
}

type Weight = [ids: number, classes: number, tags: number];
const heavier = (a: Weight, b: Weight) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];

/** The weight of one selector (no comma at its top), as the browser counts it. */
export function weightOf(selector: string): Weight {
  const weight: Weight = [0, 0, 0];
  let rest = selector;
  // `:where()` weighs nothing; `:is()`, `:not()` and `:has()` weigh as the heaviest of their list
  for (let at; (at = /:(where|is|not|has)\(/.exec(rest));) {
    const open = at.index + at[0].length;
    let end = open;
    for (let depth = 1; depth; end++) depth += rest[end] === "(" ? 1 : rest[end] === ")" ? -1 : 0;
    if (at[1] !== "where") {
      const most = parts(rest.slice(open, end - 1))
        .map(weightOf)
        .reduce((a, b) => (heavier(b, a) > 0 ? b : a));
      most.forEach((n, i) => (weight[i] += n));
    }
    rest = rest.slice(0, at.index) + rest.slice(end);
  }
  const count = (pattern: RegExp) => {
    let n = 0;
    rest = rest.replace(pattern, () => (n++, " "));
    return n;
  };
  weight[1] += count(/\[[^\]]*\]/g);
  weight[2] += count(/::[\w-]+(\([^)]*\))?/g);
  weight[0] += count(/#[\w-]+/g);
  weight[1] += count(/\.[\w-]+/g) + count(/:[\w-]+(\([^)]*\))?/g);
  weight[2] += count(/[a-z][\w-]*/gi);
  return weight;
}

/** The whole sheet's rules, read once. */
let sheetRules: Rule[] | undefined;

/**
 * The value in force on `element` for the first of `names` declared last and heaviest (a shorthand
 * and its long form are given together), as the browser chooses among the rules: their weight, then
 * their order. `lessMovement`: the system asks for it. An element under the pointer carries
 * `data-pointed`, which stands for `:hover`; one held down, `data-pressed`, for `:active`. `not (forced-colors: active)` is
 * answered, the other media queries are not.
 */
export function inForce(element: Element, names: string[], { lessMovement = false } = {}): string | null {
  let won: { weight: Weight; important: boolean; value: string } | null = null;
  for (const { selector, decls, media } of (sheetRules ??= rulesOf(stylesheet()))) {
    const name = [...names].reverse().find((n) => n in decls);
    if (!name) continue;
    if (media?.startsWith("@media") && media !== "@media not (forced-colors: active)" && !media.includes(`(prefers-reduced-motion: ${lessMovement ? "reduce" : "no-preference"})`)) continue;
    // (what WebKit alone reads)
    if (media?.includes("-webkit-hyphens")) continue;
    const important = decls[name].endsWith("!important");
    for (const one of parts(selector)) {
      if (/::|:-webkit/.test(one) || !element.matches(one.replaceAll(":hover", "[data-pointed]").replaceAll(":active", "[data-pressed]"))) continue;
      const weight = weightOf(one);
      const order = won ? Number(important) - Number(won.important) || heavier(weight, won.weight) : 1;
      if (order >= 0) won = { weight, important, value: decls[name].replace(/\s*!important$/, "") };
    }
  }
  return won?.value ?? null;
}
