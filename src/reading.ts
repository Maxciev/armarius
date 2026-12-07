// Reading a book inside Armarius: which books can be read here, what is remembered from one
// opening to the next, and how a page is dressed (paper, ink, size of the text).

import type { Book } from "./types";
import { READING_FONT_FACES } from "./readingFonts";

/** Where the reader is in one book (see `reading.rs`). */
export interface ReadingPlace {
  format: string;
  cfi?: string | null;
  fraction: number;
  at?: string;
}

export type Paper = "eink" | "cream" | "night";
/** The book's own typeface, or one of seven chosen among those of printed books. */
export type ReadingFont = "book" | "garamond" | "baskerville" | "caslon" | "crimson" | "sourceSerif" | "literata" | "atkinson";

/** How the page looks; the same for every book. */
export interface ReadingLook {
  paper: Paper;
  /** Size of the text, in percent of the usual size. */
  size: number;
  font: ReadingFont;
  /** One page, or two side by side when the window is wide enough. */
  pages: 1 | 2;
  /** Page numbers: through the whole book, or inside the chapter being read. */
  numbers: "book" | "chapter";
}

export interface ReadingMemory {
  tabs: string[];
  active: string | null;
  places: Record<string, ReadingPlace>;
  look: ReadingLook;
}

export const PAPERS: Paper[] = ["eink", "cream", "night"];
export const FONTS: ReadingFont[] = ["book", "garamond", "baskerville", "caslon", "crimson", "sourceSerif", "literata", "atkinson"];

/**
 * Each typeface offered, as it is named and the family it sets (shipped with Armarius, see
 * readingFonts.ts), with the system's look-alikes after it. Chosen among the faces most set in
 * printed books: Garamond, Baskerville and Caslon, the classics; Crimson (after Minion and
 * Garamond) and Source Serif (after Fournier), from the same families; Literata, made for long
 * reading on screens; Atkinson Hyperlegible, a plain face drawn for readers who see poorly.
 */
export const FONT_FACES: Record<Exclude<ReadingFont, "book">, { name: string; stack: string }> = {
  garamond: { name: "Garamond", stack: `"EB Garamond", Garamond, "Adobe Garamond Pro", serif` },
  baskerville: { name: "Baskerville", stack: `"Libre Baskerville", Baskerville, "Baskerville Old Face", serif` },
  caslon: { name: "Caslon", stack: `"Libre Caslon Text", "Adobe Caslon Pro", "Big Caslon", serif` },
  crimson: { name: "Crimson", stack: `"Crimson Pro", "Minion Pro", serif` },
  sourceSerif: { name: "Source Serif", stack: `"Source Serif 4", "Source Serif Pro", serif` },
  literata: { name: "Literata", stack: `"Literata", "Bookerly", "Sitka Text", Georgia, serif` },
  atkinson: { name: "Atkinson Hyperlegible", stack: `"Atkinson Hyperlegible Next", "Atkinson Hyperlegible", "Segoe UI", system-ui, sans-serif` },
};

/** The typefaces' @font-face rules, with addresses that hold inside a book's own pages too. */
export function fontFaces(base = typeof location === "undefined" ? "http://localhost/" : location.href): string {
  return READING_FONT_FACES.map(
    ([family, weight, italic, range, url]) =>
      `@font-face { font-family: "${family}"; font-style: ${italic ? "italic" : "normal"}; font-weight: ${weight}; font-display: swap; src: url("${new URL(url, base).href}") format("woff2"); unicode-range: ${range}; }`,
  ).join("\n");
}

/** A choice remembered from before the seven typefaces: the classic one is Literata, the plain one Atkinson. */
const OLD_FONTS: Record<string, ReadingFont> = { serif: "literata", sans: "atkinson" };
export const SIZE_MIN = 70;
export const SIZE_MAX = 220;
export const SIZE_STEP = 10;
export const DEFAULT_LOOK: ReadingLook = { paper: "eink", size: 110, font: "book", pages: 1, numbers: "book" };

/** What was remembered, whatever its age: anything missing or odd takes its usual value. */
export function readLook(raw: unknown): ReadingLook {
  const given = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<keyof ReadingLook, unknown>>;
  const size = typeof given.size === "number" && Number.isFinite(given.size) ? Math.round(given.size / SIZE_STEP) * SIZE_STEP : DEFAULT_LOOK.size;
  return {
    paper: PAPERS.includes(given.paper as Paper) ? (given.paper as Paper) : DEFAULT_LOOK.paper,
    size: Math.min(SIZE_MAX, Math.max(SIZE_MIN, size)),
    font: FONTS.includes(given.font as ReadingFont) ? (given.font as ReadingFont) : (OLD_FONTS[given.font as string] ?? DEFAULT_LOOK.font),
    pages: given.pages === 2 ? 2 : 1,
    numbers: given.numbers === "chapter" ? "chapter" : "book",
  };
}

export function readMemory(raw: unknown): ReadingMemory {
  const given = (raw && typeof raw === "object" ? raw : {}) as { tabs?: unknown; active?: unknown; places?: unknown; look?: unknown };
  const tabs = Array.isArray(given.tabs) ? [...new Set(given.tabs.filter((tab): tab is string => typeof tab === "string" && tab !== ""))] : [];
  const places: Record<string, ReadingPlace> = {};
  if (given.places && typeof given.places === "object") {
    for (const [book, place] of Object.entries(given.places as Record<string, Partial<ReadingPlace> | null>)) {
      if (place && typeof place.fraction === "number" && Number.isFinite(place.fraction)) {
        places[book] = { format: String(place.format ?? ""), cfi: typeof place.cfi === "string" ? place.cfi : null, fraction: Math.min(1, Math.max(0, place.fraction)), at: place.at };
      }
    }
  }
  return { tabs, active: typeof given.active === "string" && tabs.includes(given.active) ? given.active : null, places, look: readLook(given.look) };
}

/** The name a book is remembered under: its card's id, which no renaming or new index changes. */
export function readingKey(book: Book): string {
  return book.uuid || `id:${book.id}`;
}

/**
 * The formats Armarius's reader shows, the most comfortable first: a PDF's pages are shown as
 * they were printed, their text cannot be made larger, so a book that has another format is read
 * in that one.
 */
export const READABLE_FORMATS = ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "FBZ", "CBZ", "PDF"];

/** The format the book is read in here; nothing when it has none the reader shows. */
export function readableFormat(book: Book, preferred?: string | null): string | null {
  const formats = book.formats.map((format) => format.toUpperCase());
  if (preferred && READABLE_FORMATS.includes(preferred.toUpperCase()) && formats.includes(preferred.toUpperCase())) return preferred.toUpperCase();
  return READABLE_FORMATS.find((format) => formats.includes(format)) ?? null;
}

/** The file name the reading engine recognises a format by. */
export function readingFileName(format: string): string {
  const ext: Record<string, string> = { KEPUB: "kepub.epub", FBZ: "fb2.zip", AZW: "mobi", PRC: "mobi" };
  return `book.${ext[format] ?? format.toLowerCase()}`;
}

// ---------------------------------------------------------------- The page

/** Ink and paper, as an e-ink screen shows them: never pure black on pure white. */
export const PAPER_INK: Record<Paper, { ink: string; link: string; scheme: "light" | "dark" }> = {
  eink: { ink: "#22211f", link: "#22211f", scheme: "light" },
  cream: { ink: "#33291b", link: "#33291b", scheme: "light" },
  night: { ink: "#b9b5ab", link: "#b9b5ab", scheme: "dark" },
};

const SERIF = `"Literata", "Bookerly", "Sitka Text", "Iowan Old Style", "Palatino Linotype", "Book Antiqua", Georgia, serif`;

/**
 * The styles given to every page of a book. One ink for all the text and no background of the
 * book's own (the paper is Armarius's, behind the page, and shows through it: see `.reading-stage`
 * in the styles), as on an e-ink screen; pictures keep their colours.
 */
export function pageStyles(look: ReadingLook): string {
  const { ink, link, scheme } = PAPER_INK[look.paper];
  const forced = look.font === "book" ? "" : `body, body *:not(pre, code, kbd, samp, tt, math, math *) { font-family: ${FONT_FACES[look.font].stack} !important; }`;
  return `
    @namespace epub "http://www.idpf.org/2007/ops";
    ${fontFaces()}
    html {
      color-scheme: ${scheme};
      color: ${ink} !important;
      background: none !important;
      font-family: ${SERIF};
      font-size: ${look.size}% !important;
      text-rendering: optimizeLegibility;
      -webkit-font-smoothing: antialiased;
      font-kerning: normal;
      font-variant-ligatures: common-ligatures;
    }
    body { background: none !important; }
    body, body *:not(svg, svg *, img) { color: inherit !important; background-color: transparent !important; text-shadow: none !important; }
    body * { border-color: currentColor !important; }
    a:any-link { color: ${link} !important; text-decoration: underline; text-decoration-thickness: from-font; text-underline-offset: 0.15em; }
    ${forced}
    p, li, blockquote, dd {
      line-height: 1.55;
      text-align: justify;
      -webkit-hyphens: auto;
      hyphens: auto;
      hyphenate-limit-chars: 6 3 3;
      widows: 2;
      orphans: 2;
    }
    [align="left"] { text-align: left; }
    [align="right"] { text-align: right; }
    [align="center"] { text-align: center; }
    [align="justify"] { text-align: justify; }
    pre { white-space: pre-wrap !important; }
    ${look.paper === "night" ? "img, svg, video { filter: brightness(0.82); }" : ""}
    ::selection { background: ${look.paper === "night" ? "rgba(185, 181, 171, 0.3)" : "rgba(34, 33, 31, 0.18)"}; }
    aside[epub|type~="endnote"], aside[epub|type~="footnote"], aside[epub|type~="note"], aside[epub|type~="rearnote"] { display: none; }
  `;
}

// ---------------------------------------------------------------- Safety

const MARKUP = ["application/xhtml+xml", "text/html", "image/svg+xml"];
/** Elements that run code, load another document, or send the reader elsewhere. */
const UNSAFE = "script, iframe, frame, frameset, object, embed, applet, base, meta[http-equiv], link[rel~='import'], link[rel~='preload'], link[rel~='prefetch']";
const ADDRESSES = ["href", "src", "action", "formaction", "poster", "data"];

/**
 * A page of a book with everything that could run code taken out: scripts, frames, plug-ins,
 * `on…` attributes, `javascript:` addresses. A book is content from anywhere; it only shows text
 * and pictures here.
 */
export function cleanMarkup(text: string, type: string): string {
  if (!MARKUP.includes(type)) return text;
  let doc = new DOMParser().parseFromString(text, type as DOMParserSupportedType);
  // a page that is not well formed is read the forgiving way, as the engine itself would
  if (doc.querySelector("parsererror") && type !== "text/html") doc = new DOMParser().parseFromString(text, "text/html");
  for (const el of [...doc.querySelectorAll(UNSAFE)]) el.remove();
  for (const el of [...doc.querySelectorAll("*")]) {
    for (const attr of [...el.attributes]) {
      const name = attr.localName.toLowerCase();
      const scripted = /^\s*(javascript|vbscript)\s*:/i.test(attr.value) || /^\s*data\s*:\s*text\/html/i.test(attr.value);
      if (name.startsWith("on") || (ADDRESSES.includes(name) && scripted)) el.removeAttributeNode(attr);
    }
  }
  return new XMLSerializer().serializeToString(doc);
}

/** Has the engine clean every page of the book, and refuse its script files. */
export function guardBook(book: { transformTarget?: EventTarget }) {
  book.transformTarget?.addEventListener("data", (event) => {
    const detail = (event as CustomEvent<{ data: string | Blob | Promise<string | Blob>; type: string }>).detail;
    if (!MARKUP.includes(detail.type)) return;
    detail.data = Promise.resolve(detail.data).then((data) => (typeof data === "string" ? cleanMarkup(data, detail.type) : data));
  });
  book.transformTarget?.addEventListener("load", (event) => {
    const detail = (event as CustomEvent<{ isScript?: boolean; allow: boolean }>).detail;
    if (detail.isScript) detail.allow = false;
  });
}
