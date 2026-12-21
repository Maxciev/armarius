// Reading a book inside Armarius: which books can be read here, what is remembered from one
// opening to the next, and how a page is dressed (paper, ink, size of the text, margins, the space
// between lines).

import type { Book } from "./types";

/** Where the reader is in one book (see `reading.rs`). */
export interface ReadingPlace {
  format: string;
  cfi?: string | null;
  fraction: number;
  at?: string;
}

export type Paper = "eink" | "cream" | "night";
/** The white around the text: at the sides, above and under it. */
export type Margins = "narrow" | "usual" | "wide";
/** The space between the lines of a paragraph. */
export type Spacing = "tight" | "usual" | "loose";
/** The book's own typeface, or one of seven chosen among those of printed books. */
export type ReadingFont = "book" | "garamond" | "baskerville" | "caslon" | "crimson" | "sourceSerif" | "literata" | "atkinson";

/** How the page looks; the same for every book. */
export interface ReadingLook {
  paper: Paper;
  /** The one chosen while a theme that brings its own paper was worn; unset, that theme's (`lookUnder`). */
  themePaper?: Paper;
  /** Size of the text, in percent of the usual size. */
  size: number;
  font: ReadingFont;
  /** One page, or two side by side when the window is wide enough. */
  pages: 1 | 2;
  /** Page numbers: through the whole book, or inside the chapter being read. */
  numbers: "book" | "chapter";
  margins: Margins;
  spacing: Spacing;
}

export interface ReadingMemory {
  tabs: string[];
  active: string | null;
  places: Record<string, ReadingPlace>;
  look: ReadingLook;
}

export const PAPERS: Paper[] = ["eink", "cream", "night"];
export const MARGINS: Margins[] = ["narrow", "usual", "wide"];
export const SPACINGS: Spacing[] = ["tight", "usual", "loose"];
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

/** A choice remembered from before the seven typefaces: the classic one is Literata, the plain one Atkinson. */
const OLD_FONTS: Record<string, ReadingFont> = { serif: "literata", sans: "atkinson" };
export const SIZE_MIN = 70;
export const SIZE_MAX = 220;
export const SIZE_STEP = 10;
export const DEFAULT_LOOK: ReadingLook = { paper: "eink", size: 110, font: "book", pages: 1, numbers: "book", margins: "usual", spacing: "usual" };

/** What was remembered, whatever its age: anything missing or odd takes its usual value. */
export function readLook(raw: unknown): ReadingLook {
  const given = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<keyof ReadingLook, unknown>>;
  const size = typeof given.size === "number" && Number.isFinite(given.size) ? Math.round(given.size / SIZE_STEP) * SIZE_STEP : DEFAULT_LOOK.size;
  return {
    paper: PAPERS.includes(given.paper as Paper) ? (given.paper as Paper) : DEFAULT_LOOK.paper,
    ...(PAPERS.includes(given.themePaper as Paper) ? { themePaper: given.themePaper as Paper } : {}),
    size: Math.min(SIZE_MAX, Math.max(SIZE_MIN, size)),
    font: FONTS.includes(given.font as ReadingFont) ? (given.font as ReadingFont) : (OLD_FONTS[given.font as string] ?? DEFAULT_LOOK.font),
    pages: given.pages === 2 ? 2 : 1,
    numbers: given.numbers === "chapter" ? "chapter" : "book",
    margins: MARGINS.includes(given.margins as Margins) ? (given.margins as Margins) : DEFAULT_LOOK.margins,
    spacing: SPACINGS.includes(given.spacing as Spacing) ? (given.spacing as Spacing) : DEFAULT_LOOK.spacing,
  };
}

/**
 * The look shown while a theme is worn. A theme may bring its paper (`ThemeFile.paper`): books are
 * read on it until another is chosen under such a theme, and the paper of the other themes is kept.
 */
export function lookUnder(look: ReadingLook, brought?: Paper): ReadingLook {
  return brought ? { ...look, paper: look.themePaper ?? brought } : look;
}

/** What is kept of a look changed while that theme is worn: a paper chosen there is that theme's, not the others'. */
export function lookKept(before: ReadingLook, chosen: ReadingLook, brought?: Paper): ReadingLook {
  if (!brought) return chosen;
  const kept = { ...chosen, paper: before.paper };
  return chosen.paper === lookUnder(before, brought).paper ? kept : { ...kept, themePaper: chosen.paper };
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

// ---------------------------------------------------------------- Safety

/**
 * What a web view shows as a page: what says it is markup, and what says nothing it knows, whose
 * kind it guesses from the first letters. A book gives its files the type it wants.
 */
const MARKUP = /html|xml/i;
const GUESSED = /^(?!\s*[\w.+-]+\/[\w.+-]+)|unknown|^\s*text\/(?!css)/i;
/** Elements that run code, load another document, or send the reader elsewhere. */
const UNSAFE = "script, iframe, frame, frameset, object, embed, applet, base, meta[http-equiv], link[rel~='import'], link[rel~='preload'], link[rel~='prefetch']";
const ADDRESSES = ["href", "src", "action", "formaction", "poster", "data"];
/** The type a page is read as: the parser knows only these, and refuses any other. */
const readAs = (type: string): DOMParserSupportedType => (/svg/i.test(type) ? "image/svg+xml" : /xhtml/i.test(type) ? "application/xhtml+xml" : /xml/i.test(type) ? "application/xml" : "text/html");
/** An address that is code. The spaces and line ends an address loses when it is followed are taken out first. */
// eslint-disable-next-line no-control-regex -- a web view skips the control characters too
const isCode = (address: string) => /^((java|vb)script:|data:text\/(html|xml)|data:(application|image)\/[\w.+-]*xml)/i.test(address.replace(/[\u0000-\u0020]/g, ""));

/**
 * A page of a book with everything that could run code taken out: scripts, frames, plug-ins,
 * `on…` attributes, `javascript:` addresses. A book is content from anywhere; it only shows text
 * and pictures here.
 */
export function cleanMarkup(text: string, type: string): string {
  if (!MARKUP.test(type) && !GUESSED.test(type)) return text;
  const as = readAs(type);
  let doc = new DOMParser().parseFromString(text, as);
  // a page that is not well formed is read the forgiving way, as the engine itself would
  if (doc.querySelector("parsererror") && as !== "text/html") doc = new DOMParser().parseFromString(text, "text/html");
  for (const el of [...doc.querySelectorAll(UNSAFE)]) el.remove();
  // (a link's address given by an animation)
  for (const el of [...doc.querySelectorAll("animate, set")]) if (/href$/i.test(el.getAttribute("attributeName") ?? "")) el.remove();
  // (a sheet that would write the page anew, with what it likes in it)
  for (const node of [...doc.childNodes]) if (node.nodeType === 7 && node.nodeName === "xml-stylesheet" && !/type\s*=\s*["']text\/css["']/.test(node.nodeValue ?? "")) node.remove();
  for (const el of [...doc.querySelectorAll("*")]) {
    for (const attr of [...el.attributes]) {
      const name = attr.name.toLowerCase().replace(/^.*:/, "");
      if (name.startsWith("on") || (ADDRESSES.includes(name) && isCode(attr.value) && !(el.localName === "img" || el.localName === "image"))) el.removeAttributeNode(attr);
    }
  }
  return new XMLSerializer().serializeToString(doc);
}

/** Has the engine clean every page of the book, and refuse its script files. */
export function guardBook(book: { transformTarget?: EventTarget }) {
  book.transformTarget?.addEventListener("data", (event) => {
    const detail = (event as CustomEvent<{ data: string | Blob | Promise<string | Blob>; type: string }>).detail;
    const type = String(detail.type ?? "");
    if (!MARKUP.test(type) && !GUESSED.test(type)) return;
    detail.data = Promise.resolve(detail.data).then(async (data) => {
      if (!data) return data;
      const text = typeof data === "string" ? data : await data.text();
      // (a font or a picture whose type says nothing is left as it is)
      return MARKUP.test(type) || /^[\s\uFEFF]*</.test(text) ? cleanMarkup(text, type) : data;
    });
  });
  book.transformTarget?.addEventListener("load", (event) => {
    const detail = (event as CustomEvent<{ isScript?: boolean; allow: boolean }>).detail;
    if (detail.isScript) detail.allow = false;
  });
}
