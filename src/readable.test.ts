// Every word readable, in every theme: each pair of ink and ground the stylesheet uses is measured
// in every theme there is (light and dark, with and without high contrast; each column of a
// bookcase with each kind of back; the terminal; the four of `readyMade/`), and must reach 4.5 to 1, or 3 for what cannot be
// pressed yet. The flat colour under a texture is measured here; its grain, darkest and lightest, in
// `grain.test.ts`.
//
// The stylesheet is read as the browser would read it, without a page: each block is measured where
// it may stand, on the page, on a panel, and (for the column's blocks) on the column. A block that
// paints a panel's ground says its ink on the same block (`--ink: var(--surface-ink)` and the rest):
// a ground and its ink go together, whatever the block's name.

import { describe, expect, it } from "vitest";
import { rulesOf, stylesheet, type Rule } from "./testing/stylesheet";
import { LISTS } from "./dress";
import { NOTE_COLOURS } from "./notes";
import { READER_COLORS, letterOn } from "./readers";
import { READY_MADE_FILES, READY_MADE_ORDER, readyMade } from "./readyMade";
import { attribute, DRAWN } from "./testing/drawn";
import { MADE } from "./testing/madeThemes";
import { COLUMN_ORDER, LEATHER_ORDER, PAINT_ORDER, TERMINAL, WALLPAPER_ORDER, composeTheme, drawnMarks, readThemeFile, themeVars, type Back, type ThemeFile } from "./themes";

// ---------------------------------------------------------------- colours

type Rgba = [number, number, number, number];

const hex = (c: string): Rgba | null => {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(c.trim());
  if (!m) return null;
  const h = m[1].length === 3 ? [...m[1]].map((x) => x + x).join("") : m[1];
  return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), 1];
};

/** `a` laid over `b`. */
const over = (a: Rgba, b: Rgba): Rgba => [0, 1, 2].map((i) => a[i] * a[3] + b[i] * (1 - a[3])).concat(1) as Rgba;

const lum = ([r, g, b]: Rgba) => {
  const f = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};
const ratio = (a: Rgba, b: Rgba) => {
  const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
};

/** Split at the commas that are not inside brackets. */
function args(s: string): string[] {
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

type Vars = Record<string, string>;

/** A custom property's value with its own `var()` replaced, as the browser computes it on an element. */
function substitute(value: string, vars: Vars, seen: string[] = []): string | null {
  let out = "";
  let i = 0;
  while (i < value.length) {
    const at = value.indexOf("var(", i);
    if (at < 0) {
      out += value.slice(i);
      break;
    }
    out += value.slice(i, at);
    let depth = 1;
    let j = at + 4;
    for (; j < value.length && depth; j++) depth += value[j] === "(" ? 1 : value[j] === ")" ? -1 : 0;
    const [name, ...fallback] = args(value.slice(at + 4, j - 1));
    let got: string | null = null;
    if (vars[name] !== undefined && !seen.includes(name)) got = substitute(vars[name], vars, [...seen, name]);
    if (got === null && fallback.length) got = substitute(fallback.join(","), vars, seen);
    if (got === null) return null;
    out += got;
    i = j;
  }
  return out.trim();
}

/** A colour as written once its `var()` are replaced, or null when it is not one (an image, `none`). */
function colour(value: string, ground: Rgba): Rgba | null {
  const v = value.trim();
  if (v === "transparent") return [0, 0, 0, 0];
  const h = hex(v);
  if (h) return h;
  const rgba = /^rgba?\(([^)]*)\)$/.exec(v);
  if (rgba) {
    const n = rgba[1]
      .split(/[\s,/]+/)
      .filter(Boolean)
      .map(Number);
    return [n[0], n[1], n[2], n[3] ?? 1];
  }
  const mixed = /^color-mix\(in srgb,(.*)\)$/.exec(v);
  if (mixed) {
    const [a, b] = args(mixed[1]).map((part) => {
      const share = /\s(\d+(?:\.\d+)?)%$/.exec(part);
      return { c: colour(share ? part.slice(0, share.index) : part, ground), share: share ? Number(share[1]) / 100 : null };
    });
    if (!a.c || !b.c) return null;
    const p = a.share ?? (b.share !== null ? 1 - b.share : 0.5);
    // premultiplied, as color-mix does
    const alpha = a.c[3] * p + b.c[3] * (1 - p);
    if (!alpha) return [0, 0, 0, 0];
    return [0, 1, 2].map((i) => (a.c![i] * a.c![3] * p + b.c![i] * b.c![3] * (1 - p)) / alpha).concat(alpha) as Rgba;
  }
  return null;
}

// ---------------------------------------------------------------- the themes

const sheet = stylesheet();
const RULES = rulesOf(sheet);

/** The declarations of the blocks whose selector is exactly one of these, in the stylesheet's order. */
const declsOf = (...selectors: string[]): Vars => Object.assign({}, ...RULES.filter((r) => !r.media && selectors.includes(r.selector)).map((r) => r.decls));

interface Theme {
  name: string;
  /** The custom properties of <html>, computed. */
  root: Vars;
  skin: boolean;
  /** What its file asks of the drawing (`data-window-layout="apart"` and the rest), whose rules are measured in it alone. */
  drawn: Record<string, string>;
}

/** <html>'s custom properties computed: each one's `var()` replaced by the others'. */
function computed(declared: Vars): Vars {
  const out: Vars = {};
  for (const [name, value] of Object.entries(declared)) {
    if (!name.startsWith("--")) continue;
    const got = substitute(value, declared, [name]);
    if (got !== null) out[name] = got;
  }
  return out;
}

function plain(dark: boolean, high: boolean, accent?: string): Theme {
  const sel = [":root"];
  if (dark) sel.push(':root[data-theme="dark"]');
  if (high) sel.push(':root[data-contrast="high"]', ...(dark ? [':root[data-theme="dark"][data-contrast="high"]'] : []));
  if (accent) sel.push(`:root[data-accent="${accent}"]`, ...(dark ? [`:root[data-theme="dark"][data-accent="${accent}"]`] : []));
  return { name: `${dark ? "dark" : "light"}${high ? " high" : ""}${accent ? ` ${accent}` : ""}`, root: computed(declsOf(...sel)), skin: false, drawn: {} };
}

/** The attributes of a theme's drawing, by the names the stylesheet has for them. */
const drawnAttributes = (theme: ThemeFile): Record<string, string> => Object.fromEntries(Object.entries(drawnMarks(theme)).map(([name, value]) => [attribute(name), value]));

function skinned(theme: ThemeFile, name: string, options: { accent?: string; highContrast?: boolean } = {}): Theme {
  const base = declsOf(
    ":root",
    ...(theme.dark ? [':root[data-theme="dark"]'] : []),
    ...(options.highContrast ? [':root[data-contrast="high"]', ...(theme.dark ? [':root[data-theme="dark"][data-contrast="high"]'] : [])] : []),
  );
  const drawn = drawnAttributes(theme);
  const drawing = declsOf(...(Object.keys(drawn).length ? [":root[data-drawn]"] : []), ...Object.entries(drawn).map(([name, value]) => `:root[${name}="${value}"]`));
  // the theme's colours are set on <html>'s style, over the stylesheet's
  return {
    name: `${name}${options.highContrast ? " high" : ""}${options.accent ? ` ${options.accent}` : ""}`,
    root: computed({ ...base, ...drawing, ...themeVars(theme, options) }),
    skin: true,
    drawn,
  };
}

/** A theme file read, which must be taken. */
function taken(file: unknown): ThemeFile {
  const read = readThemeFile(file);
  if (!("theme" in read)) throw new Error(JSON.stringify(read.problems));
  return read.theme;
}
/** One value of the drawing, as a file writes it, beside what the file has in the same part. */
function withValue(file: unknown, key: string, value: string): object {
  const [first, second] = key.split(".");
  return { [first]: second ? { ...((file as Record<string, object | undefined>)[first] ?? {}), [second]: value } : value };
}

const ACCENTS = ["blue", "burgundy", "amber", "violet", "teal", "graphite"];
const BACKS: Back[] = ["same", ...LEATHER_ORDER, ...PAINT_ORDER.map((p) => `paint-${p}` as Back), ...WALLPAPER_ORDER.map((w) => `wall-${w}` as Back), "paint-#d9d2c3", "paint-#8a8a8a"];
const OWN = [
  { url: "", width: 200, average: "#2b3a55" },
  { url: "", width: 200, average: "#e0c9a6" },
];

export const THEMES: Theme[] = [
  ...[false, true].flatMap((dark) => [false, true].flatMap((high) => [undefined, ...ACCENTS].map((accent) => plain(dark, high, accent)))),
  ...COLUMN_ORDER.flatMap((column) => [
    ...BACKS.flatMap((back) => [false, true].map((high) => skinned(composeTheme(column, back), `${column}:${back}`, { highContrast: high }))),
    ...OWN.map((own, i) => skinned(composeTheme(column, "wall-own", undefined, own), `${column}:own${i}`)),
    ...ACCENTS.map((accent) => skinned(composeTheme(column, "same"), `${column}:same`, { accent })),
  ]),
  skinned(TERMINAL, "terminal"),
  ...READY_MADE_ORDER.flatMap((id) => [false, true].flatMap((highContrast) => [undefined, ...ACCENTS].map((accent) => skinned(readyMade(id), id, { highContrast, accent })))),
  // (a theme that has its column both ways, the darker one)
  ...READY_MADE_ORDER.flatMap((id) => {
    const theme = readyMade(id);
    if (!theme.darkColumn) return [];
    const dark = { ...theme, colors: { ...theme.colors, ...theme.darkColumn } };
    return [false, true].map((highContrast) => skinned(dark, `${id} dark column`, { highContrast }));
  }),
  // (files of version 2: three whole ones, and every value of every list on the colours of a dark theme, a loud one, two light ones, and a dark page with light panels)
  ...MADE.flatMap((file) => [false, true].flatMap((highContrast) => [undefined, ...ACCENTS].map((accent) => skinned(taken(file), file.name, { highContrast, accent })))),
  ...[READY_MADE_FILES.tiles, READY_MADE_FILES.neon, READY_MADE_FILES.printout, MADE[0], READY_MADE_FILES.grimoire].flatMap((colours, n) =>
    Object.entries(LISTS).flatMap(([key, of]) =>
      of.slice(1).map((value) => skinned(taken({ ...(colours as object), armariusTheme: 2, dress: undefined, ...withValue(colours, key, value) }), `${n} ${key} ${value}`)),
    ),
  ),
];

// ---------------------------------------------------------------- where a block may stand

/** An element's custom properties: its parent's (kept as its prototype), with its own declarations computed on them. */
function inherit(parent: Vars, own: Vars): Vars {
  const mine = Object.entries(own).filter(([k]) => k.startsWith("--"));
  if (!mine.length) return parent;
  const declared: Vars = Object.assign(Object.create(parent), Object.fromEntries(mine));
  const out: Vars = Object.create(parent);
  for (const [name, value] of mine) {
    // (a property that cannot be computed is unset: undefined hides the parent's)
    out[name] = substitute(value, declared, [name]) ?? (undefined as unknown as string);
  }
  return out;
}

/** One step of a selector: its element and its classes (states, attributes and pseudo-elements set aside). */
interface Step {
  tag: string;
  classes: string[];
}

/** A selector's alternatives (the commas at its top, and the parts of an `:is()` or `:where()` list), each as its steps. */
export function stepsOf(selector: string): Step[][] {
  // the theme's part (`:root[...]`) and a `:not(...)` say where, not what
  const plainSel = selector
    .replace(/:where\(:root(?:[^()]|\([^)]*\))*\)/g, "")
    .replace(/:root(\[[^\]]*\]|:not\([^)]*\))*/g, "")
    .replace(/:where\(:not\((?:[^()]|\([^)]*\))*\)\)/g, "")
    .replace(/:not\((?:[^()]|\([^)]*\))*\)/g, "")
    .replace(/::?[a-z-]+(\([^)]*\))?/g, (m) => (/^:(is|where)\(/.test(m) ? m : ""))
    .replace(/\[[^\]]*\]/g, "");
  const list = /:(?:is|where)\(([^()]*)\)/.exec(plainSel);
  if (list) return args(list[1]).flatMap((part) => stepsOf(plainSel.slice(0, list.index) + part + plainSel.slice(list.index + list[0].length)));
  return args(plainSel)
    .map((alt) =>
      alt
        .split(/\s*[>+~]\s*|\s+/)
        .filter(Boolean)
        .map((step) => ({ tag: /^[a-z][a-z0-9]*/i.exec(step)?.[0] ?? "", classes: [...step.matchAll(/\.([\w-]+)/g)].map((m) => m[1]) })),
    )
    .filter((steps) => steps.length);
}

/** Whether `step` is (at least) `entry`: its element, and all its classes. */
const isStep = (step: Step, entry: Step) => (!entry.tag || entry.tag === step.tag) && (entry.classes.length > 0 || !!entry.tag) && entry.classes.every((c) => step.classes.includes(c));

/** The blocks that give a panel its inks (`--ink: var(--surface-ink)`), and what they name. */
const PANEL_RULES = RULES.filter((r) => !r.media && r.decls["--ink"] === "var(--surface-ink)");
/** What a panel declares: the panel's inks, its page, its words' ink. */
const PANEL: Vars = Object.fromEntries(PANEL_RULES.flatMap((r) => Object.entries(r.decls)).filter(([k]) => k.startsWith("--") || k === "color"));

function panelOf(steps: Step[], panels: Step[][]): "self" | "inside" | null {
  for (const panel of panels) {
    const tail = steps.slice(-panel.length);
    if (tail.length === panel.length && tail.every((step, i) => isStep(step, panel[i]))) return "self";
  }
  for (const panel of panels) {
    if (steps.slice(0, -1).some((step) => isStep(step, panel[panel.length - 1]))) return "inside";
  }
  return null;
}

/** The column's own classes (`Sidebar.tsx`, `UnderWay.tsx`): their blocks stand on the column only. */
const COLUMN =
  /^(sidebar|brand|brand-button|nav|nav-item|nav-name|nav-shelf|nav-separator|settings-entry|sidebar-bottom|sidebar-scroll|under-way|work|work-[\w-]+|said-list-box|said-unseen|search-tips|under-way-open|hand-[\w-]+)$/;

/**
 * Blocks that stand on a ground of their own, drawn by another block their selector does not
 * name (the cover viewer's dark, the tabs' bar in the column's colour), by their first class.
 * A block whose selector names such a ground (`.sort-actions .secondary`) is found by itself.
 */
const STANDS_ON: [RegExp, string][] = [
  [/^viewer-/, "viewer"],
  [/^tab(-[\w-]+)?$/, "tabs"],
];

/** Grounds of what is chosen, and the blocks drawn inside them (as well as elsewhere). */
const CHOSEN: [RegExp, string][] = [[/^(cover-choice|cover-pick|cover-made|cover-fixed|cover-zoom|muted|small|link)$/, ".cover-cell[data-chosen]"]];

interface Place {
  name: string;
  vars: Vars;
  ground: Rgba;
  /** The ink a block inherits there. */
  ink: Rgba;
}

const at = (name: string, vars: Vars, groundValue: string, inkValue = "var(--ink)"): Place | null => {
  const ground = colour(substitute(groundValue, vars) ?? "", [255, 255, 255, 1]);
  const ink = ground && colour(substitute(inkValue, vars) ?? "", ground);
  return ground && ink ? { name, vars, ground: over(ground, [255, 255, 255, 1]), ink } : null;
};

/** The blocks of one class that paint an opaque ground and say its ink: grounds others may stand on. */
const GROUNDS: Record<string, Vars> = Object.fromEntries(
  RULES.filter((r) => !r.media && /^\.[\w-]+$/.test(r.selector) && (r.decls.background ?? r.decls["background-color"]) && r.decls.color).map((r) => [r.selector.slice(1), r.decls]),
);

/** The ground a block stands on when it is one of those, or null. */
function groundOf(theme: Theme, steps: Step[]): Place | null {
  const first = steps[0]?.classes[0] ?? "";
  const named =
    STANDS_ON.find(([re]) => re.test(first))?.[1] ??
    steps
      .slice(0, -1)
      .flatMap((s) => s.classes)
      .find((c) => c in GROUNDS && c !== first);
  const decls = named ? (GROUNDS[named] ?? declsOf(`.${named}`)) : null;
  if (!named || !decls) return null;
  const vars = inherit(theme.root, decls);
  return at(named, vars, decls.background ?? decls["background-color"] ?? "var(--bg)", decls.color ?? "var(--ink)");
}

/** Where an alternative of a block may stand, in a theme, and the panel's declarations when it paints one. */
function places(theme: Theme, steps: Step[], panels: Step[][]): { place: Place; own: Vars }[] {
  const page = theme.root;
  const keep = (list: { place: Place | null; own: Vars }[]) => list.filter((p): p is { place: Place; own: Vars } => !!p.place);
  if (COLUMN.test(steps[0]?.classes[0] ?? "") || steps.some((s) => s.classes.includes("sidebar"))) {
    const column = inherit(page, { ...declsOf(".sidebar"), ...(theme.skin ? declsOf(":root[data-skin] .sidebar") : {}) });
    return keep([{ place: at("column", column, "var(--sidebar)"), own: {} }]);
  }
  const where = theme.skin ? panelOf(steps, panels) : null;
  const own = groundOf(theme, steps);
  if (own) return keep([{ place: own, own: where === "self" ? PANEL : {} }]);
  // (a plain theme's panels have the page's inks)
  const panel = theme.skin ? at("panel", inherit(page, PANEL), "var(--surface)") : at("panel", page, "var(--surface)");
  if (where === "self") return keep([{ place: panel, own: {} }]);
  if (where === "inside") return keep([{ place: panel, own: {} }]);
  // and on the grounds of what is chosen, when it is drawn there
  const chosen = CHOSEN.filter(([re]) => re.test(steps[0]?.classes[0] ?? "")).map(([, selector]) => {
    const decls = declsOf(selector);
    const base = theme.skin ? inherit(page, PANEL) : page;
    return { place: at(selector, inherit(base, decls), decls.background, decls.color), own: {} };
  });
  return keep([{ place: at("page", page, "var(--bg)"), own: {} }, { place: panel, own: {} }, ...chosen]);
}

// ---------------------------------------------------------------- what is measured

/** Blocks that carry no words, or whose words stand on a ground of their own, and why. */
const NO_WORDS: Record<string, string> = {
  ".cover": "a cover's frame, under its picture",
  ".book-place .cover": "the place of a cover not drawn yet",
  ".book-place-line": "the place of a title not drawn yet",
  ".stack img,\n.stack-empty": "covers piled",
  ".stack img, .stack-empty": "covers piled",
  ".compare-cover": "a cover's frame, under its picture",
  ".compare-ghost .compare-cover img, .compare-ghost .compare-noimg": "a cover, faded: the book proposed, not chosen",
  ".compare-picked .compare-cover img, .compare-picked .compare-noimg": "a cover",
  ".queue-item img, .queue-noimg": "a cover",
  ".book-nocover": "the place of a cover a book does not have",
  ".to-read-cover": "a cover, or its place",
  ".goal-bar": "the bar of a goal, or of what was read the most: its figure is beside it",
  ".goal-bar > span": "the part of that bar that is filled",
  ".year-bar": "a bar of a chart: its figure over it is measured by itself",
  ".nav-separator": "a rule between the menu's parts",
  ".col-resize::after": "the handle between two columns",
  ".col-resize:hover::after, .col-resize:focus-visible::after": "the handle between two columns",
  '.cover-choice[aria-checked="true"] .cover-pick::before': "the round mark of the cover chosen, beside its words",
  ".color-pick": "the colour field, unseen over its swatch",
  ':root[data-furniture="light"] .cover-grid.shelves .cover-row::before': "the line of light under a row of covers",
  ".pick:hover": "the circle to choose a book, on its cover: its mark is drawn in its own colours",
  ".cover-grid[data-scrolling]:not([data-choosing]) .book-card:hover:not(:focus-visible, [data-chosen]) .pick":
    "the circle to choose a book, held back while the wall scrolls: no word in it (session 60)",
  ".veil": "the shade behind a dialog: the words are on the dialog",
  ':root[data-drawn="own"][data-panels-frame="box"] .veil': "the shade behind a dialog: the words are on the dialog",
  ':root[data-panels-frame="double"] .veil': "the shade behind a dialog: the words are on the dialog",
  ':root[data-column-entries="lamps"] .nav-item:not(.nav-shelf)::before': "the hexagon round an entry's sign",
  ':root[data-column-entries="lamps"] .nav-item.active::before': "the hexagon round an entry's sign",
  ':root[data-titles-rule="circuit"] .brand::after, :root[data-titles-rule="circuit"] .page-head::after': "the rule drawn under a title",
  ':root[data-fields-tick="lamp"] input:is([type="checkbox"], [type="radio"]):is(:checked, :indeterminate[type="checkbox"])': "a box ticked: its words are beside it",
  ':root[data-window-layout="bitten"] .sidebar::after': "the bitten edge of the column",
  ':root[data-window-layout="bitten"] .sidebar:not(.rail) .sidebar-scroll::after': "the circuit drawn at the column's foot",
  ':root[data-titles-manner="square"] .page-head h1::before': "the square drawn before a page's title",
  ':root[data-titles-rule="line"] .page-head::after': "the rule drawn under a page's head",
  ':root[data-panels-title="ruled"] :is(.panel:not(.confirming) > h2, .settings-sub, .book-part-head)::after': "the rule drawn from a title to the box's edge",
  ':root[data-fields-tick="lamp"] input:is([type="checkbox"], [type="radio"]):disabled': "a box to tick: its words are beside it",
  ':where(html:not([data-fields-tick="lamp"])) input:is([type="checkbox"], [type="radio"])': "a box to tick, where WebKit draws it: its words are beside it",
  ':where(html:not([data-fields-tick="lamp"])) input:is([type="checkbox"], [type="radio"]):is(:checked, :indeterminate[type="checkbox"])': "a box ticked: its words are beside it",
  ':where(html:not([data-fields-tick="lamp"])) input:is([type="checkbox"], [type="radio"]):disabled': "a box to tick: its words are beside it",
  ':root[data-window-bar="bar"] .tile-bar-version': "on the bar over the window, in the column's colour with its small words' ink: measured with the column",
  ':root[data-panels-frame="box"] .veil': "the shade behind a dialog: the words are on the dialog",
  ':root[data-titles-rule="ornament"] .page-head::after': "the rule drawn under a page's head",
  ':root[data-covers-row="line"] .cover-grid.shelves .cover-row::before': "the line under a row of covers",
  ':root[data-panels-title="centred"] :is(.panel:not(.confirming) > h2:first-child, .settings-sub, .book-part-head)::before, :root[data-panels-title="centred"] :is(.panel:not(.confirming) > h2:first-child, .settings-sub, .book-part-head)::after':
    "the lines on either side of a title",
  ".palette-layer": "the shade behind the palette: the words are on the palette",
  ".connector-dot": "the dot of an assistant connected: its name is beside it",
  ".settings .connector-dot": "the dot of an assistant connected: its name is beside it",
  ".reader-dot-initial": "a letter on the e-reader's own colour, in the ink that reads on it (`letterOn`), measured below",
  ".person-dot": "a letter on the person's own colour, in the ink that reads on it, as an e-reader's",
  ".reading-turn:hover, .reading-turn:focus-visible": "the arrow at the edge of the book's page, on the book's own paper",
  '.hang-preview[aria-busy="true"]': "a picture being drawn",
};

/** What cannot be pressed yet, or not yet again: 3 to 1. */
const DISABLED = /:disabled|\[disabled\]|aria-disabled="true"|\[data-awaited\]/;

interface Miss {
  theme: string;
  line: number;
  selector: string;
  place: string;
  ratio: number;
  min: number;
}

/** The contrast of a block's ink on its ground where it stands, and the least it owes. */
function measure(rule: Rule, place: Place, own: Vars): { ratio: number; min: number } | null {
  const d = { ...own, ...rule.decls };
  const vars = inherit(place.vars, d);
  const bgValue = d["background-color"] ?? d.background;
  let ground = place.ground;
  if (bgValue !== undefined) {
    const v = substitute(bgValue, vars);
    if (v === null) return null;
    if (!/^(none|inherit|initial|unset)$/.test(v)) {
      // a picture or a gradient is not measured here (the textures are session 53's)
      const c = colour(v, place.ground);
      if (!c) return null;
      ground = over(c, place.ground);
    }
  }
  const inkValue = d.color;
  // the ink inherited (no colour said) is the one where it stands
  let ink: Rgba | null = place.ink;
  if (inkValue !== undefined && !/^(inherit|currentcolor)$/i.test(inkValue)) {
    const v = substitute(inkValue, vars);
    if (v === null) return null;
    ink = colour(v, ground);
  }
  if (!ink || ink[3] === 0) return null;
  let fg = over(ink, ground);
  let bg = ground;
  const opacity = d.opacity !== undefined ? Number(d.opacity) : 1;
  if (opacity < 1) {
    fg = over([fg[0], fg[1], fg[2], opacity], place.ground);
    bg = over([bg[0], bg[1], bg[2], opacity], place.ground);
  }
  return { ratio: ratio(fg, bg), min: DISABLED.test(rule.selector) ? 3 : 4.5 };
}

/** The blocks measured: those that say an ink, a ground or a strength, outside the themes' own values. */
function measured(rules: Rule[]): Rule[] {
  return rules.filter((r) => {
    if (/^:root(\[[^\]]*\]|:not\([^)]*\))*$/.test(r.selector) || r.selector in NO_WORDS) return false;
    // the blocks that give a panel its inks: its ground is drawn by its own blocks
    if (r.decls["--ink"] === "var(--surface-ink)" && !("background" in r.decls)) return false;
    if (/::(selection|placeholder|-webkit)/.test(r.selector)) return false;
    return "color" in r.decls || "background" in r.decls || "background-color" in r.decls || "opacity" in r.decls;
  });
}

/** Whether a block applies in this theme (a rule of the themes, of the terminal, of the dark…). */
function appliesIn(rule: Rule, theme: Theme): boolean {
  const s = rule.selector;
  // (a block of the plain themes only, as the sheet and its column: not on a bookcase)
  const plainOnly = /:root:not\(\[data-skin\]\)/.test(s);
  if (plainOnly && theme.skin) return false;
  if (!plainOnly && /\[data-skin/.test(s) && !theme.skin) return false;
  // (a piece of a drawing: only where the theme asks for it)
  for (const [, name, value] of s.replace(/:not\((?:[^()]|\([^)]*\))*\)/g, "").matchAll(DRAWN)) if (value ? theme.drawn[name] !== value : !theme.drawn[name]) return false;
  if (/\[data-skin="terminal"\]/.test(s) && theme.name !== "terminal") return false;
  if (/:root:not\(\[data-theme="light"\]\)|\[data-theme="dark"\]/.test(s) || rule.media?.includes("prefers-color-scheme")) return false;
  if (/\[data-contrast="high"\]/.test(s) && !theme.name.includes(" high")) return false;
  return true;
}

function misses(rules: Rule[], themes: Theme[]): Miss[] {
  const panels = rules.filter((r) => !r.media && r.decls["--ink"] === "var(--surface-ink)").flatMap((r) => stepsOf(r.selector));
  const out: Miss[] = [];
  for (const rule of measured(rules)) {
    const alternatives = stepsOf(rule.selector);
    for (const theme of themes) {
      if (!appliesIn(rule, theme)) continue;
      for (const steps of alternatives) {
        for (const { place, own } of places(theme, steps, panels)) {
          const got = measure(rule, place, own);
          if (got && got.ratio < got.min - 0.005) out.push({ theme: theme.name, line: rule.line, selector: rule.selector, place: place.name, ratio: Math.round(got.ratio * 100) / 100, min: got.min });
        }
      }
    }
  }
  return out;
}

/** The misses grouped by block and place: the worst theme, and how many themes miss. */
function report(found: Miss[]): string[] {
  const byRule = new Map<string, Miss[]>();
  for (const m of found) {
    const key = `${m.line} ${m.selector} (${m.place})`;
    byRule.set(key, [...(byRule.get(key) ?? []), m]);
  }
  return [...byRule.entries()].map(([key, ms]) => {
    const worst = ms.reduce((a, b) => (b.ratio < a.ratio ? b : a));
    return `${key}: ${worst.ratio} in ${worst.theme} (needs ${worst.min}; ${new Set(ms.map((m) => m.theme)).size} themes)`;
  });
}

describe("every word readable", () => {
  it("reads a stylesheet's blocks, its selectors and its colours as the browser does", () => {
    const rules = rulesOf(":root {\n  --a: #000;\n}\n@media (width > 1px) {\n  .x { color: var(--a, red); }\n}\n.y:hover { background: color-mix(in srgb, #ffffff 50%, transparent); }");
    expect(rules.map((r) => [r.selector, r.line, r.media ?? ""])).toEqual([
      [":root", 1, ""],
      [".x", 5, "@media (width > 1px)"],
      [".y:hover", 7, ""],
    ]);
    expect(substitute("var(--b, var(--a))", { "--a": "#123456" })).toBe("#123456");
    expect(colour("color-mix(in srgb, #ffffff 50%, transparent)", [0, 0, 0, 1])).toEqual([255, 255, 255, 0.5]);
    expect(stepsOf(":where(:root[data-skin]) :is(.chip, .language select):where(:not(.sidebar *))")).toEqual([
      [{ tag: "", classes: ["chip"] }],
      [
        { tag: "", classes: ["language"] },
        { tag: "select", classes: [] },
      ],
    ]);
    expect(stepsOf(".context-menu button.danger:hover::before")).toEqual([
      [
        { tag: "", classes: ["context-menu"] },
        { tag: "button", classes: ["danger"] },
      ],
    ]);
  });

  const leather =
    ":root {\n  --bg: #1d3027;\n  --surface: #ecdcc6;\n  --ink: #f2ebe0;\n  --muted: #c8c0b0;\n  --surface-ink: #22180e;\n  --surface-muted: #5a4a3a;\n}\n:where(:root[data-skin]) :is(.held) {\n  --ink: var(--surface-ink);\n  --muted: var(--surface-muted);\n  --bg: var(--surface);\n  color: var(--ink);\n}\n";
  const leatherTheme = (rules: Rule[]): Theme => ({ name: "leather", root: computed(rules[0].decls), skin: true, drawn: {} });

  it("finds a panel that takes the page's ink, as the bar of the books chosen did on leather", () => {
    const rules = rulesOf(`${leather}.bar {\n  background: var(--surface);\n}\n.held {\n  background: var(--surface);\n}\n.held .count {\n  color: var(--muted);\n}\n`);
    expect(misses(rules, [leatherTheme(rules)]).map((m) => `${m.selector} ${m.place}`)).toEqual([".bar page"]);
  });

  it("finds a word that cannot be pressed drawn too pale", () => {
    const rules = rulesOf(`${leather}.go:disabled {\n  opacity: 0.4;\n}\n`);
    expect(misses(rules, [leatherTheme(rules)]).map((m) => m.selector)).toContain(".go:disabled");
  });

  it("measures every pair of ink and ground of the stylesheet, in every theme", () => {
    expect(THEMES.length).toBeGreaterThan(300);
    expect(report(misses(RULES, THEMES))).toEqual([]);
  }, 60_000);

  it("keeps the page's words readable under each of the five colours of a highlight, on every paper", () => {
    const stage = declsOf(".reading-stage", ".reading-stage[data-paper]");
    const papers: Record<string, Vars> = { eink: stage };
    for (const { selector, decls, media } of RULES) {
      // (cream, night, and the night of a theme that has its own)
      const paper = /^(.*)\.reading-stage\[data-paper="(\w+)"\]$/.exec(selector);
      if (paper && !media) papers[paper[2] + paper[1]] = { ...(papers[paper[2] + paper[1]] ?? papers[paper[2]] ?? stage), ...decls };
    }
    expect(Object.keys(papers).length).toBeGreaterThanOrEqual(4);
    const mixed: Record<string, (a: number, b: number) => number> = { multiply: (a, b) => (a * b) / 255, screen: (a, b) => 255 - ((255 - a) * (255 - b)) / 255 };
    const low: string[] = [];
    for (const [name, vars] of Object.entries(papers)) {
      const [paper, ink] = [colour(vars["--paper"], [0, 0, 0, 1])!, colour(vars["--paper-ink"], [0, 0, 0, 1])!];
      const mix = mixed[vars["--note-blend"]];
      const strength = Number(vars["--note-strength"]);
      const drawn: [string, Rgba][] = NOTE_COLOURS.map((note) => {
        const c = colour(vars[`--note-${note}`], paper)!;
        // laid over the page as a marker's ink is, and only laid over it, should the mixing not be done
        const marker = (under: Rgba): Rgba => over([mix(under[0], c[0]), mix(under[1], c[1]), mix(under[2], c[2]), strength], under);
        const plain = (under: Rgba): Rgba => over([c[0], c[1], c[2], strength], under);
        for (const [how, lay] of [["mixed", marker] as const, ["plain", plain] as const]) {
          const got = ratio(lay(ink), lay(paper));
          if (got < 4.5) low.push(`${name} ${note} ${how}: ${got.toFixed(2)}`);
        }
        return [note, marker(paper)];
      });
      // and each is seen on its paper, and told from the four others
      for (const [i, [a, x]] of drawn.entries())
        for (const [b, y] of [["paper", paper] as [string, Rgba], ...drawn.slice(i + 1)]) {
          const far = Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
          if (far < 25) low.push(`${name} ${a} and ${b}: ${far.toFixed(0)} apart`);
        }
    }
    expect(low).toEqual([]);
  });

  it("names in the panels' rule only what stands on a panel's ground", () => {
    // a block named there takes the panel's inks: if its own block paints nothing (a quiet button,
    // words alone since session 48), those inks fall on the page's back, dark wood ink on leather
    const panels = RULES.filter((r) => !r.media && r.decls["--ink"] === "var(--surface-ink)").flatMap((r) => stepsOf(r.selector));
    // (rows that are drawn only inside a panel, whose ground they show)
    const inside: Record<string, string> = {
      "book-table-row": ".book-table",
      "reading-toc-item": ".reading-panel",
      "shelf-menu-item": ".shelf-menu",
      "queue-item": ".panel.sort-queue",
    };
    const transparent = (r: Rule) => /^(transparent|none)$/.test(r.decls.background ?? r.decls["background-color"] ?? "");
    const paints = (r: Rule) => !transparent(r) && !!(r.decls.background ?? r.decls["background-color"]);
    const bare = panels
      .filter((steps) => steps.length === 1 && steps[0].classes.length === 1)
      .map((steps) => steps[0].classes[0])
      .filter((name) => !(name in inside))
      .filter((name) => RULES.some((r) => !r.media && r.selector === `.${name}` && transparent(r)))
      // painted again on a bookcase by a block of its own
      .filter((name) => !RULES.some((r) => !r.media && /\[data-skin\]/.test(r.selector) && r.selector.endsWith(`.${name}`) && paints(r)));
    expect(bare).toEqual([]);
  });

  // ---- what the design audit of December 2026 measured on the pixels, and the blocks above do not say

  /** The least contrast of `of` over the themes, with the theme it is in. */
  const least = (of: (theme: Theme) => number | null) =>
    THEMES.map((theme) => ({ name: theme.name, ratio: of(theme) }))
      .filter((x): x is { name: string; ratio: number } => x.ratio !== null && x.ratio < 4.495)
      .map((x) => `${x.name} ${x.ratio.toFixed(2)}`);
  const column = (theme: Theme) => inherit(theme.root, { ...declsOf(".sidebar"), ...declsOf(theme.skin ? ":root[data-skin] .sidebar" : ":root:not([data-skin]) .sidebar") });
  const seen = (value: string, vars: Vars, ground: Rgba) => over(colour(substitute(value, vars)!, ground)!, ground);

  it("writes a field's example in an ink that reads, on every system and on every ground a field has", () => {
    // (in the open, not in the block WebKit alone reads: on Windows it kept Chromium's grey)
    const rule = RULES.find((r) => r.selector === "::placeholder" && !r.media);
    expect(rule?.decls.color).toBe("var(--muted)");
    const white: Rgba = [255, 255, 255, 1];
    expect(
      least((theme) => {
        const panel = theme.skin ? inherit(theme.root, PANEL) : theme.root;
        const places: [Vars, string][] = [
          [column(theme), "var(--surface)"],
          [theme.root, "var(--bg)"],
          [panel, "var(--surface)"],
          [panel, "var(--bg)"],
        ];
        return Math.min(...places.map(([vars, value]) => ((ground) => ratio(seen(rule!.decls.color, vars, ground), ground))(seen(value, vars, white))));
      }),
    ).toEqual([]);
  }, 30_000);

  it("keeps the time and the detail of a message readable, one done and one that failed", () => {
    for (const part of [".said-time", ".said-detail"])
      for (const state of ["ok", "error"])
        expect(
          least(
            (theme) =>
              measure(
                RULES.find((r) => r.selector === part && !r.media)!,
                at(state, theme.root, `var(--${state}-bg)`, `var(--${state}-ink)`)!,
                {},
              )?.ratio ?? null,
          ),
          `${part} ${state}`,
        ).toEqual([]);
  });

  it("keeps the small words readable on the line chosen in the palette", () => {
    const CHOSEN_LINE = '.palette-item[aria-selected="true"]';
    const rules = (end: string, theme: Theme): Vars =>
      Object.assign(
        {},
        ...RULES.filter((r) => !/forced-colors/.test(r.media ?? "") && args(r.selector).some((one) => one.endsWith(end) && appliesIn({ ...r, selector: one, media: undefined }, theme))).map(
          (r) => r.decls,
        ),
      );
    expect(
      least((theme) => {
        const panel = theme.skin ? inherit(theme.root, PANEL) : theme.root;
        const line = rules(CHOSEN_LINE, theme);
        const vars = inherit(panel, line);
        const under = seen("var(--surface)", panel, [255, 255, 255, 1]);
        const value = substitute(line.background, vars)!;
        const ground = colour(value, under);
        if (!ground) return null;
        const words = (rules(`${CHOSEN_LINE} .muted`, theme).color ?? "var(--muted)").replace("inherit", line.color ?? "var(--ink)");
        return ratio(seen(words, vars, over(ground, under)), over(ground, under));
      }),
    ).toEqual([]);
  }, 30_000);

  it("writes the letter in an e-reader's dot in the ink that reads on its colour", () => {
    // (white alone was 4.1 to 1 on the orange, 3.2 on the pink)
    for (const color of [...READER_COLORS, "#ffffff", "#000000", "#777777", "#102030"]) expect(ratio(hex(letterOn(color))!, hex(color)!), color).toBeGreaterThanOrEqual(4.5);
    expect(letterOn("#2263a0")).toBe("#ffffff");
  });

  it("draws the handle of a table's column at 3 to 1 on its head, in every theme", () => {
    // (it was a line of the theme: 1.26 in the light theme, 1.38 in the dark one)
    const mark = RULES.find((r) => r.selector === ".col-resize::after" && !r.media)!.decls.background;
    const head = declsOf(".book-table-head").background;
    const white: Rgba = [255, 255, 255, 1];
    expect(
      THEMES.map((theme) => {
        const panel = theme.skin ? inherit(theme.root, PANEL) : theme.root;
        const ground = seen(head, panel, seen("var(--surface)", panel, white));
        return { name: theme.name, r: ratio(seen(mark, panel, ground), ground) };
      })
        .filter((x) => x.r < 3)
        .map((x) => `${x.name} ${x.r.toFixed(2)}`),
    ).toEqual([]);
  }, 30_000);

  it("gives the column's small words 4.5 to 1 on its colour", () => {
    const low = THEMES.map((t) => ({ name: t.name, r: ratio(colour(t.root["--sidebar-muted"] ?? t.root["--muted"], [0, 0, 0, 1])!, colour(t.root["--sidebar"], [0, 0, 0, 1])!) }))
      .filter((x) => x.r < 4.5)
      .map((x) => `${x.name} ${x.r.toFixed(2)}`);
    expect(low).toEqual([]);
  });
});
