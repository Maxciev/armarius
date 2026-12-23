// How a theme draws the window: some forty named values, each a closed list or a number within
// bounds (docs/CONNECTOR.md, "A theme"). The three dresses are three sets of them (`SETS`), and a
// theme's file of version 2 says its own, one by one, over a dress or over the window as it is
// drawn plainly. Nothing here is a text that is drawn, nor an address.
//
// A closed value is an attribute of <html> named after its key ("window.layout" is
// `data-window-layout`), which the stylesheet draws (`styles/20-grid.css` to `22-tiles.css`, each
// the pieces first made for one dress, and `24-drawn.css`); a number is a custom property.

export type Dress = "grid" | "street" | "tiles";
/** The dresses there are: The Grid's, Neon City's and Omarchy's. */
export const DRESSES: Dress[] = ["grid", "street", "tiles"];

/** The closed lists. The first of each is the window as it is drawn plainly: no attribute, no rule. */
export const LISTS = {
  "corners.shape": ["round", "cut", "scoop", "notch", "squircle"],
  "window.layout": ["joined", "apart", "bitten"],
  "window.frame": ["none", "line", "double", "two-colours"],
  "window.bar": ["none", "strip", "bar", "stamp"],
  "column.entries": ["plain", "lamps", "slabs", "lines", "framed", "underlined"],
  "column.rule": ["line", "ruled", "hatched", "dashed"],
  "titles.case": ["as-written", "heads", "capitals"],
  "titles.weight": ["usual", "light", "bold"],
  "titles.manner": ["plain", "lit", "doubled", "square"],
  "titles.rule": ["none", "line", "double", "circuit", "broken", "ornament"],
  "covers.frame": ["plain", "line", "double", "corner", "mount"],
  "covers.row": ["light", "line", "console", "broken", "dashes"],
  "panels.frame": ["plain", "box", "double", "broken", "inlaid"],
  "panels.title": ["plain", "band", "slab", "ruled", "centred"],
  "panels.shadow": ["usual", "lit", "hard", "flat", "printed"],
  "buttons.corners": ["own", "four", "two", "one"],
  "buttons.case": ["as-written", "capitals"],
  "buttons.face": ["text", "titles"],
  "buttons.text": ["usual", "small", "smaller"],
  "buttons.edge": ["none", "faint", "line", "second"],
  "buttons.chosen": ["plain", "lamp", "accent", "underlined"],
  "buttons.main": ["plain", "halo", "bar", "printed"],
  "fields.frame": ["plain", "box", "cut", "barred", "underlined"],
  "fields.tick": ["plain", "lamp"],
  "fields.progress": ["smooth", "segments", "hatched", "squares"],
  "shape.size": ["usual", "snug", "small"],
  motion: ["none", "light", "glitch"],
  states: ["usual", "bright"],
} as const;
export type ListKey = keyof typeof LISTS;
export type ValueOf<K extends ListKey> = (typeof LISTS)[K][number];

/** The numbers: the least, the most, and the window's own. Pixels, or shares of a letter's size (em). */
export const NUMBERS = {
  "window.gap": [0, 24, 12],
  "frames.weight": [1, 4, 1],
  "titles.tracking": [0, 0.2, 0],
  "titles.apart": [0, 0.3, 0],
  "titles.size": [20, 44, 34],
  "titles.book": [20, 36, 30],
  "buttons.size": [0, 16, 8],
  "buttons.tracking": [0, 0.1, 0],
} as const;
export type NumberKey = keyof typeof NUMBERS;

type Lists = { [K in ListKey]: ValueOf<K> };
type Numbers = Record<NumberKey, number>;
/** Every value of the drawing of a window. */
export interface Drawing extends Lists, Numbers {
  /** The corners of small things, of panels, of the window. */
  "corners.sizes": [number, number, number];
  /** The second lamp: what is chosen or at work, where a value says "lamp". */
  "marks.lamp": string;
}

const PLAIN: Drawing = {
  ...(Object.fromEntries(Object.entries(LISTS).map(([key, of]) => [key, of[0]])) as Lists),
  ...(Object.fromEntries(Object.entries(NUMBERS).map(([key, [, , own]]) => [key, own])) as Numbers),
  "corners.sizes": [6, 12, 18],
  "marks.lamp": "#ffb84d",
};

/** The three dresses, each a set of the values above and nothing else. */
export const SETS: Record<Dress, Drawing> = {
  grid: {
    ...PLAIN,
    "corners.shape": "cut",
    "corners.sizes": [7, 12, 18],
    "window.layout": "apart",
    "window.frame": "double",
    "window.bar": "strip",
    "column.entries": "lamps",
    "column.rule": "ruled",
    "titles.case": "capitals",
    "titles.tracking": 0.08,
    "titles.size": 26,
    "titles.book": 24,
    "titles.weight": "light",
    "titles.manner": "lit",
    "titles.rule": "circuit",
    "covers.frame": "double",
    "covers.row": "console",
    "panels.frame": "double",
    "panels.title": "band",
    "panels.shadow": "lit",
    "buttons.corners": "four",
    "buttons.size": 9,
    "buttons.case": "capitals",
    "buttons.tracking": 0.035,
    "buttons.text": "small",
    "buttons.edge": "faint",
    "buttons.chosen": "lamp",
    "buttons.main": "halo",
    "fields.frame": "cut",
    "fields.tick": "lamp",
    "fields.progress": "segments",
    "shape.size": "snug",
    motion: "light",
  },
  street: {
    ...PLAIN,
    "corners.shape": "cut",
    "corners.sizes": [9, 16, 16],
    "window.layout": "bitten",
    "window.bar": "stamp",
    "column.entries": "slabs",
    "column.rule": "hatched",
    "titles.case": "heads",
    "titles.tracking": 0.02,
    "titles.size": 42,
    "titles.weight": "bold",
    "titles.manner": "doubled",
    "titles.rule": "broken",
    "covers.frame": "corner",
    "covers.row": "broken",
    "panels.frame": "broken",
    "panels.title": "slab",
    "panels.shadow": "hard",
    "buttons.corners": "one",
    "buttons.size": 9,
    "buttons.case": "capitals",
    "buttons.tracking": 0.03,
    "buttons.face": "titles",
    "buttons.edge": "second",
    "buttons.chosen": "underlined",
    "buttons.main": "bar",
    "fields.frame": "barred",
    "fields.progress": "hatched",
    "shape.size": "snug",
    motion: "glitch",
    states: "bright",
  },
  tiles: {
    ...PLAIN,
    "window.layout": "apart",
    "window.gap": 8,
    "window.frame": "two-colours",
    "window.bar": "bar",
    "column.entries": "lines",
    "column.rule": "dashed",
    "titles.size": 24,
    "titles.book": 24,
    "titles.weight": "bold",
    "titles.manner": "square",
    "titles.rule": "line",
    "covers.frame": "line",
    "covers.row": "dashes",
    "panels.frame": "box",
    "panels.title": "ruled",
    "panels.shadow": "flat",
    "buttons.text": "smaller",
    "buttons.edge": "line",
    "buttons.chosen": "accent",
    "fields.frame": "box",
    "fields.progress": "squares",
    "shape.size": "small",
  },
};

// ---------------------------------------------------------------- read from a file

/** The values a file of version 2 says itself, by their keys. */
export type Own = Partial<Drawing>;
const isObject = (value: unknown): value is Record<string, unknown> => !!value && typeof value === "object" && !Array.isArray(value);
const isNumber = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);
const within = (value: number, from: number, to: number) => Math.min(to, Math.max(from, value));

/** What stands at "part.key" in a file, or at "key". */
function valueAt(file: unknown, path: string): unknown {
  const [first, second] = path.split(".");
  const part = isObject(file) ? file[first] : undefined;
  return second === undefined ? part : isObject(part) ? part[second] : undefined;
}

/** What a file says of the drawing (its lamp aside): a value that is of no list is left out, a number is brought within its bounds. */
/** The most a hollow or a stepped corner may take: past it, it eats the first letters of what it holds (looked at, session C9). */
const HELD: Partial<Record<Drawing["corners.shape"], { sizes: [number, number, number]; buttons: number }>> = {
  scoop: { sizes: [8, 14, 18], buttons: 10 },
  notch: { sizes: [6, 10, 16], buttons: 7 },
};
function held<T extends Own>(own: T): T {
  const most = own["corners.shape"] && HELD[own["corners.shape"]];
  if (!most) return own;
  const sizes = own["corners.sizes"]?.map((n, i) => Math.min(n, most.sizes[i]));
  const button = own["buttons.size"];
  return { ...own, ...(sizes ? { "corners.sizes": sizes } : {}), ...(button === undefined ? {} : { "buttons.size": Math.min(button, most.buttons) }) };
}

export function readOwn(file: object): Own {
  const own: Record<string, unknown> = {};
  for (const [key, of] of Object.entries(LISTS)) {
    const value = valueAt(file, key);
    if ((of as readonly unknown[]).includes(value)) own[key] = value;
  }
  for (const [key, [from, to]] of Object.entries(NUMBERS)) {
    const value = valueAt(file, key);
    if (isNumber(value)) own[key] = within(value, from, to);
  }
  const sizes = valueAt(file, "corners.sizes");
  if (Array.isArray(sizes) && sizes.length === 3 && sizes.every(isNumber)) own["corners.sizes"] = sizes.map((n) => within(Math.round(n), 0, 24));
  return held(own as Own);
}

type PartOf<K extends keyof Drawing> = K extends `${infer P}.${string}` ? P : never;
/** The same values as a theme's file writes them: { "window.gap": 8 } is { window: { gap: 8 } }. */
export type Written = { [P in PartOf<keyof Drawing>]?: { [K in keyof Drawing as K extends `${P}.${infer Name}` ? Name : never]?: Drawing[K] } } & Pick<Own, "motion" | "states">;
export function asWritten(own: Own): Written {
  const out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(own)) {
    const [first, second] = key.split(".");
    if (second === undefined) out[first] = value;
    else out[first] = { ...(out[first] as object | undefined), [second]: value };
  }
  return out as Written;
}

/** The whole drawing: a dress's set, or the plain window's, with what the file says over it. */
export const drawingOf = (dress: Dress | undefined, own: Own = {}): Drawing => held({ ...(dress ? SETS[dress] : PLAIN), ...own });

// ---------------------------------------------------------------- put on <html>

/** "window.layout" as the attribute's name in `dataset`: `windowLayout`. */
const nameOf = (key: string) => key.replace(/\.(\w)/, (_, letter: string) => letter.toUpperCase());
/** Every name `attributesOf` may write in `dataset`. */
export const ATTRIBUTES: readonly string[] = ["drawn", "apart", ...Object.keys(LISTS).map(nameOf)];

/**
 * The attributes of a drawing. `own`: a file of version 2 (its inks are worked out for its colours,
 * `24-drawn.css`). `light`: its rows stand on a line of light, which "covers.row" draws another way.
 */
export function attributesOf(drawing: Drawing, dress: Dress | undefined, { own, light }: { own: boolean; light: boolean }): Record<string, string> {
  const out: Record<string, string> = { drawn: own ? "own" : "set" };
  // (Neon City's letters are set apart in every script but Arabic, the others' in those that have capitals)
  if (dress === "street") out.apart = "all";
  for (const [key, of] of Object.entries(LISTS)) {
    const value = drawing[key as ListKey];
    if (value !== of[0] && (key !== "covers.row" || light)) out[nameOf(key)] = value;
  }
  return out;
}

const SHAPES: Record<ValueOf<"corners.shape">, string> = { round: "round", cut: "bevel", scoop: "scoop", notch: "notch", squircle: "squircle" };

/** The custom properties of a drawing: its numbers, and the corners made of them. */
export function numbersOf(drawing: Drawing): Record<string, string> {
  const [small, medium, large] = drawing["corners.sizes"];
  const cut = `${drawing["buttons.size"]}px`;
  const corners = { own: null, four: cut, two: `0 ${cut} 0 ${cut}`, one: `0 0 ${cut} 0` }[drawing["buttons.corners"]];
  return {
    "--corner": SHAPES[drawing["corners.shape"]],
    "--cut-xs": `${Math.round(small * 0.7)}px`,
    "--cut-s": `${small}px`,
    "--cut-m": `${medium}px`,
    "--cut-l": `${large}px`,
    "--weight": `${drawing["frames.weight"]}px`,
    "--window-gap": `${drawing["window.layout"] === "apart" ? drawing["window.gap"] : 0}px`,
    "--title-page": `${drawing["titles.size"]}px`,
    "--title": `${drawing["titles.book"]}px`,
    "--set-title": `${drawing["titles.tracking"]}em`,
    "--set-page": `${drawing["titles.apart"]}em`,
    "--set-control": `${drawing["buttons.tracking"]}em`,
    ...(corners ? { "--control-radius": corners, "--control-corner": "var(--corner)" } : {}),
    "--lamp": drawing["marks.lamp"],
  };
}
