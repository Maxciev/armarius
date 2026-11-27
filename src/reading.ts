// Reading a book inside Librarian: which books can be read here, what is remembered from one
// opening to the next, and how a page is dressed (paper, ink, size of the text).

import type { Book } from "./types";

/** Where the reader is in one book (see `reading.rs`). */
export interface ReadingPlace {
  format: string;
  cfi?: string | null;
  fraction: number;
  at?: string;
}

export type Paper = "eink" | "cream" | "night";
export type ReadingFont = "book" | "serif" | "sans";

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
export const FONTS: ReadingFont[] = ["book", "serif", "sans"];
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
    font: FONTS.includes(given.font as ReadingFont) ? (given.font as ReadingFont) : DEFAULT_LOOK.font,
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

/** The formats Librarian's reader shows, the most comfortable first. */
export const READABLE_FORMATS = ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "FBZ", "CBZ"];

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
const SANS = `"Inter", "Segoe UI", "Helvetica Neue", system-ui, sans-serif`;

/**
 * The styles given to every page of a book. One ink for all the text and no background of the
 * book's own (the paper is Librarian's, behind the page, and shows through it: see `.reading-stage`
 * in the styles), as on an e-ink screen; pictures keep their colours.
 */
export function pageStyles(look: ReadingLook): string {
  const { ink, link, scheme } = PAPER_INK[look.paper];
  const forced = look.font === "book" ? "" : `body, body *:not(pre, code, kbd, samp, tt, math, math *) { font-family: ${look.font === "sans" ? SANS : SERIF} !important; }`;
  return `
    @namespace epub "http://www.idpf.org/2007/ops";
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
