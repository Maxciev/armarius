// What a theme's file may say, and what makes a theme hold here, written once: the prompt of
// Settings › Look ("Make your own with your AI") and what the connector answers to `theme_format`
// (docs/CONNECTOR.md, "A theme") are both made from it. In English only: an assistant reads it.
//
// `readThemeFile` (`themes.ts`) is what takes a file or refuses it. The lists of values here are
// its own, and `themeFormat.test.ts` holds that every key it reads is described, and no other.

import { PAPERS, type Paper } from "./reading";
import { READY_MADE_FILES } from "./readyMade";
import { SCENES, type SceneKind } from "./scenes";
import { DRESSES, LISTS, NUMBERS, type Dress, type ListKey, type NumberKey, type ValueOf } from "./dress";
import { CONTRAST_CHECKS, FACES, FILE_FURNITURE, TEXTURES, type Face, type Furniture, type Texture } from "./themes";

type Means<V extends string> = Record<V, string>;

/** What a key takes. */
export type Takes =
  | { kind: "colour" }
  | { kind: "one"; of: readonly string[]; means: Record<string, string> }
  | { kind: "yesNo" }
  | { kind: "number"; from: number; to: number }
  /** Three whole numbers of pixels. */
  | { kind: "three"; from: number; to: number }
  | { kind: "text"; most: number }
  /** The format's version: what a file is written in, and what is read too. */
  | { kind: "exactly"; value: number; too: number };

export interface Key {
  /** Where it stands in the file, "colors.bg". */
  at: string;
  takes: Takes;
  says: string;
  /** A file without it is refused. */
  needed?: true;
}

// (each list of values with what it draws: a value added to the format does not compile until it is said)
const TEXTURE: Means<Texture> = {
  none: "flat colour",
  wood: "oak's grain",
  paper: "faint fibres",
  brushed: "brushed metal",
  leather: "a fine grain of leather",
  paint: "a painted wall, barely uneven",
  stripes: "striped wallpaper, busy, in colours of its own: `bg` must be close to them",
  floral: "flowered wallpaper, busy, in colours of its own",
  leopard: "leopard wallpaper, busy, in colours of its own",
};
const FURNITURE: Means<"paper" | "light" | "screen"> = { paper: "a printer's double rule", light: "a line of light in `marks.glow`, or the accent", screen: "nothing, the rows stand free" };
const SCENE: Means<SceneKind> = {
  bars: "the pale bands of listing paper",
  skyline: "a city at night by the water",
  horizon: "a ruled floor running to the horizon",
  sky: "an old chart of the stars",
  arcade: "a wall of tall arched windows",
  circuit: "a dotted plan crossed by lit traces, over a ruled floor",
  traces: "the back of a circuit board, its traces and its plates",
  pixels: "small squares scattered on a grid, thicker toward the window's foot",
};
const DRESS: Means<Dress> = {
  grid: "a console of light, for a very dark theme",
  street: "a street terminal, for a very dark theme with one loud accent",
  tiles: "a tiled desktop, for a dark theme in a monospace",
};
const FACE: Means<Face> = {
  system: "the system's own",
  serif: "Literata, a book's serif",
  mono: "the system's monospace",
  garamond: "EB Garamond, an old book's serif",
  caslon: "Libre Caslon, a sturdier old serif",
  hyperlegible: "Atkinson Hyperlegible, a very clear sans serif",
  chakra: "Chakra Petch, technical, its corners cut",
  michroma: "Michroma, very wide and technical, for titles only",
  oxanium: "Oxanium, angular and technical",
  jetbrains: "JetBrains Mono, a programmer's monospace",
};
const PAPER: Means<Paper> = { eink: "an e-ink screen's grey", cream: "a paperback's cream", night: "pale ink on near black" };

/** What each value of a drawing draws (`dress.ts`), but the first of a list, which is the window as it is; the values whose names say it are not said again. */
const DRAWS: { [K in ListKey]: { says: string; means: Omit<Partial<Means<ValueOf<K>>>, "at"> } } = {
  "corners.shape": { says: "the shape of every cornered thing below", means: { scoop: "hollow, as a label's", notch: "stepped, as in Art Deco" } },
  "window.layout": { says: "the column and the page", means: { apart: "two pieces with a gap", bitten: "the column's edge notched" } },
  "window.frame": { says: "round each, when apart", means: { "two-colours": "accent and glow round the one in use" } },
  "window.bar": { says: "the version and the day, true ones", means: { strip: "over the page", bar: "over the window", stamp: "small, over the title's line" } },
  "column.entries": {
    says: "the column's entries",
    means: {
      lamps: "signs in hexagons, the open one lit",
      slabs: "the open one filled with `sidebarInk`",
      lines: "a tint and a bar at its side",
      underlined: "a table of contents, in the titles' typeface",
    },
  },
  "column.rule": { says: "between its parts", means: {} },
  "titles.case": { says: "capitals", means: { heads: "for titles", capitals: "for titles, tabs and tables too" } },
  "titles.weight": { says: "their weight", means: {} },
  "titles.manner": { says: "a page's title", means: { lit: "glowing", doubled: "in the accent, a second print behind", square: "after a small square" } },
  "titles.rule": { says: "under it", means: { circuit: "traces", broken: "in lengths, hatched at its end", ornament: "lozenges between two lines" } },
  "covers.frame": { says: "round a cover", means: { corner: "one corner marked, one cut", mount: "on a mount, as a print" } },
  "covers.row": { says: "under a row, with `furniture` `light`", means: { console: "steps in light" } },
  "panels.frame": { says: "panels, menus and dialogs", means: { box: "one line", broken: "one corner cut, lengths of accent on its edge", inlaid: "a second line inside" } },
  "panels.title": { says: "a panel's title", means: { slab: "on the accent", ruled: "a line runs from it", centred: "between two lines" } },
  "panels.shadow": { says: "under what stands over the page", means: { hard: "black, unblurred", printed: "unblurred, in `lineStrong`, under panels too" } },
  "buttons.corners": { says: "which are shaped", means: { own: "none, `shape.radius` rounds them" } },
  "buttons.case": { says: "their words", means: {} },
  "buttons.face": { says: "their typeface", means: {} },
  "buttons.text": { says: "their size", means: {} },
  "buttons.edge": { says: "round the quiet ones", means: { second: "in `glow`" } },
  "buttons.chosen": { says: "the one chosen", means: {} },
  "buttons.main": { says: "the main button", means: { bar: "a bar of `glow` at its side", printed: "a hard shadow" } },
  "fields.frame": { says: "fields", means: { barred: "a bar at their start" } },
  "fields.tick": { says: "what is ticked", means: {} },
  "fields.progress": { says: "progress", means: {} },
  "shape.size": { says: "small words, for a wide typeface", means: { small: "all of the text" } },
  motion: {
    says: "once each time",
    means: { light: "a light along the rule as a page opens; menus, the palette, dialogs and messages flicker as they open", glitch: "the title shakes as a page opens, a cover under the pointer" },
  },
  states: { says: "red, green and amber, for a dark theme", means: {} },
};
const COUNTS: Record<NumberKey, string> = {
  "window.gap": "pixels between the two, when apart",
  "frames.weight": "every line's, in pixels",
  "titles.tracking": "small titles' letters set apart, in em",
  "titles.apart": "a page's title's, in em",
  "titles.size": "a page's title, in pixels",
  "titles.book": "a book's",
  "buttons.size": "their corners, in pixels (a scoop at most 10, a notch 7)",
  "buttons.tracking": "their letters set apart, in em",
};

const colour = (at: string, says: string, needed?: true): Key => ({ at, takes: { kind: "colour" }, says, needed });
const one = <V extends string>(at: string, of: readonly (V | Furniture)[], means: Means<V>, says: string): Key => ({ at, takes: { kind: "one", of, means }, says });
const drawn = (at: ListKey): Key => ({ at, takes: { kind: "one", of: LISTS[at], means: DRAWS[at].means as Record<string, string> }, says: DRAWS[at].says });
const count = (at: NumberKey): Key => ({ at, takes: { kind: "number", from: NUMBERS[at][0], to: NUMBERS[at][1] }, says: COUNTS[at] });
const strength = (at: string, says: string): Key => ({ at, takes: { kind: "number", from: 0, to: 1 }, says });

/** Every key of a theme's file, in the order it is written. */
export const FORMAT: readonly Key[] = [
  { at: "armariusTheme", takes: { kind: "exactly", value: 2, too: 1 }, says: "the format's version; the keys from `corners` on are read in 2 alone", needed: true },
  { at: "name", takes: { kind: "text", most: 60 }, says: "the theme's name" },
  { at: "dark", takes: { kind: "yesNo" }, says: "whether the background is dark; worked out from `bg`, whatever is written here" },
  colour("colors.bg", "the page's background: the covers and the page's words stand on it", true),
  colour("colors.surface", "panels, cards, dialogs and buttons, on the page", true),
  colour("colors.surface2", "on the panels: fields, the thing under the pointer, the one chosen", true),
  colour("colors.sidebar", "the left column, beside the page over the window's whole height", true),
  colour("colors.sidebarInk", "the column's words", true),
  colour("colors.ink", "the main text, on the page and on the panels", true),
  colour("colors.muted", "the secondary text: authors, dates, hints", true),
  colour("colors.line", "faint rules", true),
  colour("colors.lineStrong", "the borders of buttons and fields", true),
  colour("colors.accent", "the main button, links, the active choice", true),
  colour("colors.accentInk", "the words on the accent", true),
  colour("colors.surfaceInk", "the panels' words, when `ink` does not read there (pale panels on a dark page)"),
  colour("colors.surfaceAccent", "the accent on the panels and the main button, when `accent` does not read there"),
  one("texture.sidebar", TEXTURES, TEXTURE, "the column's material"),
  colour("texture.sidebarGrain", "the darker colour the column's material goes toward"),
  strength("texture.sidebarStrength", "how much of its grain is seen"),
  one("texture.page", TEXTURES, TEXTURE, "the page's material"),
  colour("texture.pageGrain", "the darker colour the page's material goes toward"),
  strength("texture.pageStrength", "how much of its grain is seen: less than the column's"),
  colour("shelf.top", "the plank under a row of covers: its top, which catches the light (the three together, or none)"),
  colour("shelf.front", "its front"),
  colour("shelf.edge", "its lower edge, the darkest"),
  { at: "bookcase", takes: { kind: "yesNo" }, says: "a wooden shelf under every row of covers, for a column of wood; it takes the place of `furniture`" },
  one("furniture", FILE_FURNITURE, FURNITURE, "what a row of covers stands on, when it is not a bookcase"),
  one("scene.kind", SCENES, SCENE, "a drawing behind the page, in the place of its texture"),
  colour("scene.line", "what the scene is drawn in: words stand on it, so close to `bg` (needed with a scene)"),
  colour("scene.light", "what shines in the scene; close to `bg` too"),
  { at: "marks.prompt", takes: { kind: "yesNo" }, says: "a prompt and a cursor round the page's title" },
  colour("marks.glow", "the light round the titles and the covers, for a dark theme; the second colour of a drawing"),
  colour("marks.lamp", "what is chosen, where a value is `lamp`; 4.5:1 on `bg` and `surface` (amber on the dark, or `accent`, if left out)"),
  one("dress", DRESSES, DRESS, "a set of all the keys below, which they then change one by one; without it, they start from the window as it is"),
  one("paper", PAPERS, PAPER, "what a book is read on, until the reader chooses"),
  colour("darkColumn.sidebar", "a second, darker column the user may turn to, for a theme whose column is loud (the two together)"),
  colour("darkColumn.sidebarInk", "its words, at least 7:1 on it"),
  { at: "shape.radius", takes: { kind: "three", from: 0, to: 24 }, says: "the small, medium and large roundings; 0, 0, 0 for square corners" },
  one("shape.text", FACES, FACE, "the interface's typeface: small words, so a plain one"),
  one("shape.titles", FACES, FACE, "the titles' typeface: where the character goes"),
  drawn("shape.size"),
  drawn("corners.shape"),
  { at: "corners.sizes", takes: { kind: "three", from: 0, to: 24 }, says: "those of small things, of panels, of the window (a scoop's at most 8, 14, 18, a notch's 6, 10, 16)" },
  count("frames.weight"),
  drawn("window.layout"),
  count("window.gap"),
  drawn("window.frame"),
  drawn("window.bar"),
  drawn("column.entries"),
  drawn("column.rule"),
  drawn("titles.case"),
  drawn("titles.weight"),
  count("titles.size"),
  count("titles.book"),
  count("titles.tracking"),
  count("titles.apart"),
  drawn("titles.manner"),
  drawn("titles.rule"),
  drawn("covers.frame"),
  drawn("covers.row"),
  drawn("panels.frame"),
  drawn("panels.title"),
  drawn("panels.shadow"),
  drawn("buttons.corners"),
  count("buttons.size"),
  drawn("buttons.case"),
  count("buttons.tracking"),
  drawn("buttons.face"),
  drawn("buttons.text"),
  drawn("buttons.edge"),
  drawn("buttons.chosen"),
  drawn("buttons.main"),
  drawn("fields.frame"),
  drawn("fields.tick"),
  drawn("fields.progress"),
  drawn("motion"),
  drawn("states"),
];

/** The checks of `readThemeFile`, in words. */
const WORDS_OF: Record<string, string> = {
  ink: "`ink` on `bg`",
  inkSurface: "`ink` on `surface` (or `surfaceInk`, when it is given)",
  muted: "`muted` on `bg`",
  sidebar: "`sidebarInk` on `sidebar`",
  accentInk: "`accentInk` on `accent`",
  accent: "`accent` on `bg`",
};

/** What makes a theme hold here: what is refused first, then what is only seen. */
export const RULES: readonly string[] = [
  `Contrast (WCAG), refused below: ${CONTRAST_CHECKS.map((check) => `${WORDS_OF[check.key]} ${check.min}:1`).join("; ")}. Aim higher than the least: 10:1 for \`ink\`, 5.5:1 for \`muted\`, 4.5:1 for \`accent\`. A colour that only just holds is moved toward black or white by Armarius wherever a texture or a scene passes under it, and is no longer the one you chose.`,
  "Words stand on the page itself, not only on panels. So keep `bg` clearly dark (a luminance under 0.05) or clearly light (over 0.6): on a mid tone nothing reads well, and the covers look dull.",
  "Book covers are bright and of every colour, and there are dozens on the page: they are the picture, the theme is the wall. Keep `bg` calm, of a low saturation; put the character in the column, the accent, the titles and the scene.",
  "The column and the page touch over the window's whole height. Either nearly the same tone (1.02 to 1.2:1, parted by a rule), or plainly another (a loud column on a near black page, wood beside leather). In between looks like a mistake.",
  "`surface` is one step from `bg` (1.05 to 1.25:1), `surface2` one more step the same way (1.08 to 1.2:1 from `surface`). Or panels of quite another material (parchment on the night): then give `surfaceInk` and `surfaceAccent`.",
  "`line` is hardly seen (1.2 to 1.7:1 on `bg`), `lineStrong` is seen without being looked at (1.9 to 3:1, more under a dress of light).",
  "One accent, and one only: it says where to press. It is neither the column's colour nor the ink's, unless the column is loud on purpose. `marks.glow` may be a second colour, for light alone.",
  "Greys belong to the theme: tint `ink`, `muted`, `surface` and the lines toward the background's hue. Pure black, pure white and neutral greys look unfinished.",
  "Materials go together and are few: wood, leather, paint and paper with a serif title and roundings of 2 to 8; brushed metal with a plain title; a scene or a dress with a technical face and square or cut corners. A texture and a scene on the page are not drawn together: the scene wins. A wallpaper on the page asks for a plain column.",
  "`scene.line` and `scene.light` are 1.1 to 2.4:1 on `bg`: a drawing one notices after the books. Brighter, Armarius fades the whole scene until the words read.",
  "Moods: a study or a library, wood, leather or paper, warm inks; night and stars, `sky`; a city or a machine, `skyline`, `traces`, `circuit` or `horizon`; a printer or a terminal, `bars` or `pixels`; a cloister or a gallery, `arcade`.",
  "A dress asks for a very dark `bg` and for `furniture` `light`. Without one, the window keeps its own quiet shapes, right for most themes; the keys from `corners` on change them one by one, for the light as for the dark. Choose those that say one same thing (a printed label, a poster, a machine), leave the others out, and give `titles.size` less with a wide typeface.",
  "Only these keys: no address, no picture, no style sheet, no other typeface. What is not understood is left out.",
];

// ---------------------------------------------------------------- For the connector

/** What every colour is, said once (`$defs`). */
const COLOUR = { type: "string", pattern: "^#[0-9a-fA-F]{6}$" };

/** What the values of a list draw, those whose names do not say it: " (a: ...; b: ...)". */
function saying({ of, means }: Extract<Takes, { kind: "one" }>): string {
  const said = of.filter((value) => means[value]).map((value) => `${value}: ${means[value]}`);
  return said.length ? ` (${said.join("; ")})` : "";
}

function schemaOf({ takes, says }: Key): Record<string, unknown> {
  switch (takes.kind) {
    case "colour":
      return { $ref: "#/$defs/colour", description: says };
    case "one":
      return { enum: takes.of, description: `${says}${saying(takes)}` };
    case "yesNo":
      return { type: "boolean", description: says };
    case "number":
      return { type: "number", minimum: takes.from, maximum: takes.to, description: says };
    case "three":
      return { type: "array", items: { type: "integer", minimum: takes.from, maximum: takes.to }, minItems: 3, maxItems: 3, description: `${says}, in pixels` };
    case "text":
      return { type: "string", maxLength: takes.most, description: says };
    case "exactly":
      return { enum: [takes.value, takes.too], description: says };
  }
}

interface Schema {
  $defs?: { colour: typeof COLOUR };
  type: "object";
  properties: Record<string, unknown>;
  required?: string[];
  additionalProperties: false;
}

/** The format as a JSON Schema: what `theme_try` takes. */
export function themeSchema(): Schema {
  const empty = (): Schema => ({ type: "object", properties: {}, additionalProperties: false });
  const whole: Schema = { $defs: { colour: COLOUR }, ...empty() };
  const need = (of: Schema, name: string) => {
    if (!of.required?.includes(name)) (of.required ??= []).push(name);
  };
  for (const key of FORMAT) {
    const [first, second] = key.at.split(".");
    if (second === undefined) {
      whole.properties[first] = schemaOf(key);
      if (key.needed) need(whole, first);
      continue;
    }
    const part = (whole.properties[first] ??= empty()) as Schema;
    part.properties[second] = schemaOf(key);
    if (key.needed) {
      need(part, second);
      need(whole, first);
    }
  }
  return whole;
}

/** A theme whose drawing is its own: what the shipped ones, which name a dress or none, do not show. */
const DRAWN_EXAMPLE = {
  armariusTheme: 2,
  name: "Night train",
  dark: true,
  colors: {
    bg: "#0d1117",
    surface: "#151b24",
    surface2: "#1f2833",
    sidebar: "#101620",
    sidebarInk: "#e8e2d2",
    ink: "#e8e2d2",
    muted: "#a9a796",
    line: "#232c38",
    lineStrong: "#5f6a78",
    accent: "#d9a441",
    accentInk: "#1a1204",
  },
  furniture: "light",
  shape: { text: "hyperlegible", titles: "caslon" },
  corners: { shape: "notch", sizes: [4, 8, 14] },
  window: { layout: "apart", gap: 10, frame: "line" },
  column: { entries: "framed" },
  titles: { size: 30, rule: "ornament" },
  covers: { frame: "line", row: "line" },
  panels: { frame: "inlaid", title: "centred" },
  buttons: { corners: "four", size: 4, edge: "line", chosen: "accent" },
};

/** What `theme_format` answers: the format, what makes a theme hold, and examples: themes shipped (a scene, a dress, panels of their own), and one drawn value by value. */
export function themeFormat(): { schema: Schema; rules: readonly string[]; examples: unknown[] } {
  const shipped = (["printout", "tiles", "grimoire"] as const).map((id) => ({ ...(READY_MADE_FILES[id] as object), armariusTheme: 2 }));
  return { schema: themeSchema(), rules: RULES, examples: [...shipped, DRAWN_EXAMPLE] };
}

// ---------------------------------------------------------------- For one's own AI, by copying

/** A key's value in the prompt's skeleton. */
function shownAs({ takes, says, needed }: Key): string {
  switch (takes.kind) {
    case "colour":
      return JSON.stringify(`#rrggbb, ${needed ? "" : "optional: "}${says}`);
    case "one":
      return JSON.stringify(takes.of.join(" | "));
    case "yesNo":
      return "false";
    case "number":
      return String(takes.to / 2);
    case "three":
      return "[4, 8, 12]";
    case "text":
      return JSON.stringify("Name of the theme");
    case "exactly":
      return String(takes.value);
  }
}

/** What a person pastes into their assistant to have a theme made; `describe` is the line they fill in. */
export function themePrompt(describe: string): string {
  const lines: string[] = [];
  const parts = [...new Set(FORMAT.map((key) => key.at.split(".")[0]))];
  for (const part of parts) {
    const keys = FORMAT.filter((key) => key.at.split(".")[0] === part);
    if (keys[0].at === part) lines.push(`  "${part}": ${shownAs(keys[0])}`);
    else lines.push(`  "${part}": {\n${keys.map((key) => `    "${key.at.split(".")[1]}": ${shownAs(key)}`).join(",\n")}\n  }`);
  }
  // (a colour's own line says what it is; the others are said under the skeleton)
  const said = FORMAT.filter(({ takes }) => takes.kind !== "colour" && takes.kind !== "exactly" && takes.kind !== "text").map(({ at, takes, says }) => {
    // (no list beside it here, as a schema has: every value is named, those that say themselves too)
    const means = takes.kind === "one" ? ` (${takes.of.map((value) => `"${value}"${takes.means[value] ? `: ${takes.means[value]}` : ""}`).join("; ")})` : "";
    const range = takes.kind === "number" ? `, ${takes.from} to ${takes.to}` : takes.kind === "three" ? `, in pixels, ${takes.from} to ${takes.to}` : "";
    return `- ${at}: ${says}${range}${means}`;
  });
  return `You will design a colour theme for Armarius, a desktop app for a library of e-books.
Answer with one JSON object and nothing else: no explanation, no comments, no code fence.

The theme I want: ${describe}

Exact format (every colour as "#rrggbb"; only "armariusTheme" and the eleven first "colors" are needed, leave out what the theme does not need):
{
${lines.join(",\n")}
}

What the other keys mean:
${said.join("\n")}

What makes a theme hold here:
${RULES.map((rule) => `- ${rule}`).join("\n")}`;
}
