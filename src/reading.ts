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

/** Where a book is asked to be opened: in which of its files, at which place, looking for what. */
export interface ReadingStart {
  /** One of its formats; else the one it was left in. */
  format?: string;
  /** An address of the book (its contents', a link's) or a CFI; before `fraction` when both are given. */
  href?: string;
  /** A part of the book, 0 to 1. */
  fraction?: number;
  /** Words to find there: "Search" opens with them, and the first place at or after the one given is gone to. */
  find?: string;
}

export type Paper = "eink" | "cream" | "night";
/** The white around the text: at the sides, above and under it. */
export type Margins = "narrow" | "usual" | "wide";
/** The space between the lines of a paragraph. */
export type Spacing = "tight" | "usual" | "loose";
/** The book's own typeface, one of seven chosen among those of printed books, or one the computer has (`ReadingLook.ownFont`). */
export type ReadingFont = "book" | "garamond" | "baskerville" | "caslon" | "crimson" | "sourceSerif" | "literata" | "atkinson" | "own";
/** A page after the other, or a chapter scrolled from its beginning to its end. */
export type Flow = "pages" | "scrolled";

/** How the page looks; the same for every book, but for the paper of books of pages (`pagesPaper`). */
export interface ReadingLook {
  paper: Paper;
  /** The one chosen while a theme that brings its own paper was worn; unset, that theme's (`lookUnder`). */
  themePaper?: Paper;
  /** The one chosen in a book of pages (`PAGE_FORMATS`), kept for those alone; unset, a light one (`lookUnder`). */
  pagesPaper?: Paper;
  /** Size of the text, in percent of the usual size. */
  size: number;
  font: ReadingFont;
  /** The name of a typeface of the computer, for `font: "own"`; kept while another is chosen. */
  ownFont?: string;
  /** How fast the voice that reads aloud goes (`RATES`), and the one chosen for each language, by its first letters ("fr"). */
  rate?: number;
  voices?: Record<string, string>;
  /** The lines of a paragraph all end at the same place, as long as the book does not say otherwise; else none does, and no word is cut. */
  justify: boolean;
  flow: Flow;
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
export const FONTS: ReadingFont[] = ["book", "garamond", "baskerville", "caslon", "crimson", "sourceSerif", "literata", "atkinson", "own"];

/**
 * Each typeface offered, as it is named and the family it sets (shipped with Armarius, see
 * readingFonts.ts), with the system's look-alikes after it. Chosen among the faces most set in
 * printed books: Garamond, Baskerville and Caslon, the classics; Crimson (after Minion and
 * Garamond) and Source Serif (after Fournier), from the same families; Literata, made for long
 * reading on screens; Atkinson Hyperlegible, a plain face drawn for readers who see poorly.
 */
export const FONT_FACES: Record<Exclude<ReadingFont, "book" | "own">, { name: string; stack: string }> = {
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
/** How fast the voice that reads aloud goes: its own pace is 1. */
export const RATES = [0.75, 1, 1.25, 1.5, 1.75, 2, 2.5] as const;

export const DEFAULT_LOOK: ReadingLook = { paper: "eink", size: 110, font: "book", justify: true, flow: "pages", pages: 1, numbers: "book", margins: "usual", spacing: "usual" };

/**
 * The name of a typeface as it is typed, without what would end the text it is written in (a page's
 * style: `pageStyles`); empty when nothing is left of it.
 */
export function typefaceName(typed: unknown): string {
  if (typeof typed !== "string") return "";
  // eslint-disable-next-line no-control-regex -- a line end would end the name too
  const name = typed.replace(/[\u0000-\u001f\u007f"\\{}<>;]/g, " ").replace(/\s+/g, " ");
  return name.trim().slice(0, 80).trim();
}

/** What was remembered, whatever its age: anything missing or odd takes its usual value. */
export function readLook(raw: unknown): ReadingLook {
  const given = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<keyof ReadingLook, unknown>>;
  const size = typeof given.size === "number" && Number.isFinite(given.size) ? Math.round(given.size / SIZE_STEP) * SIZE_STEP : DEFAULT_LOOK.size;
  const ownFont = typefaceName(given.ownFont);
  const font = FONTS.includes(given.font as ReadingFont) ? (given.font as ReadingFont) : (OLD_FONTS[given.font as string] ?? DEFAULT_LOOK.font);
  return {
    paper: PAPERS.includes(given.paper as Paper) ? (given.paper as Paper) : DEFAULT_LOOK.paper,
    ...(PAPERS.includes(given.themePaper as Paper) ? { themePaper: given.themePaper as Paper } : {}),
    ...(PAPERS.includes(given.pagesPaper as Paper) ? { pagesPaper: given.pagesPaper as Paper } : {}),
    size: Math.min(SIZE_MAX, Math.max(SIZE_MIN, size)),
    font: font === "own" && !ownFont ? DEFAULT_LOOK.font : font,
    ...(ownFont ? { ownFont } : {}),
    ...(RATES.includes(given.rate as (typeof RATES)[number]) ? { rate: given.rate as number } : {}),
    ...(given.voices && typeof given.voices === "object" ? { voices: Object.fromEntries(Object.entries(given.voices).filter(([, voice]) => typeof voice === "string")) } : {}),
    justify: given.justify !== false,
    flow: given.flow === "scrolled" ? "scrolled" : "pages",
    pages: given.pages === 2 ? 2 : 1,
    numbers: given.numbers === "chapter" ? "chapter" : "book",
    margins: MARGINS.includes(given.margins as Margins) ? (given.margins as Margins) : DEFAULT_LOOK.margins,
    spacing: SPACINGS.includes(given.spacing as Spacing) ? (given.spacing as Spacing) : DEFAULT_LOOK.spacing,
  };
}

/**
 * The formats whose pages are pictures, or drawn as they were printed: a comic, a PDF. At night a
 * PDF's page is turned over, which suits text and not pictures (`12-reading.css`): these open on a
 * light paper, in their true colours.
 */
const PAGE_FORMATS = ["PDF", "CBZ", "CBR"];
const ofPages = (format?: string | null) => PAGE_FORMATS.includes(format ?? "");

/**
 * The look a book of that format is shown with while a theme is worn. A theme may bring its paper
 * (`ThemeFile.paper`): books are read on it until another is chosen under such a theme, and the
 * paper of the other themes is kept. A book of pages has the paper chosen in such a book, whatever
 * the theme; until one is, the paper of the other books when it is light, else the e-ink one.
 */
export function lookUnder(look: ReadingLook, brought?: Paper, format?: string | null): ReadingLook {
  const usual = brought ? (look.themePaper ?? brought) : look.paper;
  const paper = ofPages(format) ? (look.pagesPaper ?? (usual === "night" ? "eink" : usual)) : usual;
  return { ...look, paper };
}

/**
 * What is kept of a look changed in a book of that format while that theme is worn. A paper chosen
 * in a book of pages is for those books alone; chosen in another under a theme that brings its
 * paper, it is that theme's, not the others'.
 */
export function lookKept(before: ReadingLook, chosen: ReadingLook, brought?: Paper, format?: string | null): ReadingLook {
  const kept = { ...chosen, paper: before.paper };
  if (chosen.paper === lookUnder(before, brought, format).paper) return kept;
  return { ...kept, [ofPages(format) ? "pagesPaper" : brought ? "themePaper" : "paper"]: chosen.paper };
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
 * in that one. A comic is read from its CBZ, or from its CBR, whose pictures the program takes
 * out of the archive for the engine (`reading.rs`): the same pages, a moment longer to open.
 */
export const READABLE_FORMATS = ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "FBZ", "CBZ", "CBR", "PDF"];

/**
 * The formats of the book the reader shows, the most comfortable first. With more than one, the
 * book's page offers the choice: the pages of a PDF as they were printed, though it has an EPUB.
 */
export function readableFormats(book: Book): string[] {
  const formats = book.formats.map((format) => format.toUpperCase());
  return READABLE_FORMATS.filter((format) => formats.includes(format));
}

/**
 * The format the book is read in here; nothing when it has none the reader shows. `preferred`:
 * the one chosen on its page, or the one it was left in, when the book still has it.
 */
export function readableFormat(book: Book, preferred?: string | null): string | null {
  const formats = book.formats.map((format) => format.toUpperCase());
  if (preferred && READABLE_FORMATS.includes(preferred.toUpperCase()) && formats.includes(preferred.toUpperCase())) return preferred.toUpperCase();
  return READABLE_FORMATS.find((format) => formats.includes(format)) ?? null;
}

/**
 * The file name the reading engine recognises a format by. (A CBR reaches it as a zip of its
 * pictures, which is what a CBZ is: the engine opens no RAR.)
 */
export function readingFileName(format: string): string {
  const ext: Record<string, string> = { KEPUB: "kepub.epub", FBZ: "fb2.zip", AZW: "mobi", PRC: "mobi", CBR: "cbz" };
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
 * An address that leaves the book (session 75b): one of the network (`https:`, `http:`, `//…`) or
 * of any other place with a scheme of its own (`file:`…). By the time a page is cleaned, the engine
 * has made the book's own files `blob:` addresses; a picture may be written in the page (`data:`).
 * The spaces and line ends an address loses when it is followed are taken out first.
 */
// eslint-disable-next-line no-control-regex -- a web view skips the control characters too
const isFar = (address: string) => ((a) => /^[\\/]{2}/.test(a) || (/^[a-z][\w+.-]*:/i.test(a) && !/^(blob|data):/i.test(a)))(address.replace(/[\u0000-\u0020]/g, ""));
/** The attributes that make a page ask for a file, but on a link (`a`, `area`), followed only when pressed. */
const FETCHED = ["src", "srcset", "imagesrcset", "href", "poster", "background", "data", "action", "formaction", "lowsrc", "dynsrc", "longdesc", "manifest", "icon"];
/** Whether one of the addresses of an attribute leaves the book (a `srcset` holds several, between sizes). */
const anyFar = (value: string, many: boolean) => (many ? value.split(/[\s,]+/).some(isFar) : isFar(value));

/**
 * A style with every address that leaves the book taken out: `url(…)` becomes `none`, an
 * `@import` of such an address goes, and so does such an address written as text where a picture
 * may be given (`image-set("…" 1x)`). A style may write its letters as escapes (`u\72 l(` is
 * `url(`): they are read first, only when something is taken out. A style that asks nothing is
 * left as it was.
 */
export function cleanStyle(text: string): string {
  if (!/url|@import|image-set|\\/i.test(text)) return text;
  // (an escape kept as it is when what it stands for could change the style's shape: a quote, a bracket, a line end)
  const read = text.replace(/\\([0-9a-f]{1,6})[ \t\n\r\f]?|\\([g-z])/gi, (whole, hex: string | undefined, letter: string | undefined) => {
    if (letter) return letter;
    const code = parseInt(hex ?? "", 16);
    const char = code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : "";
    return /^[\w:/.@%?=&#~+-]$/.test(char) ? char : whole;
  });
  let changed = false;
  const far = (whole: string, address: string, instead: string) => (isFar(address) ? ((changed = true), instead) : whole);
  const clean = read
    .replace(/@import\s*(?:url\(\s*)?(["']?)([^"')\s;]*)\1\s*\)?[^;{}]*;?/gi, (whole, _q, address: string) => far(whole, address, ""))
    .replace(/url\(\s*(["']?)([^"')]*?)\1\s*\)/gi, (whole, _q, address: string) => far(whole, address, "none"))
    .replace(/(?<!content\s*:[^;{}]*)(["'])([^"'\n]*)\1/gi, (whole, quote: string, address: string) => far(whole, address, `${quote}${quote}`));
  return changed ? clean : text;
}

/**
 * A style whose justified text is justified only while the reader wants it (`ReadingLook.justify`):
 * the book's "justify" becomes a value the page's own style may change (`pageStyles`). Said anew
 * for the whole page, it would put its centred titles at the start of the line too.
 */
export function justifyByChoice(text: string): string {
  return text.replace(/(?<![\w-])((?:-epub-)?text-align\s*:\s*)justify(?![\w-])/gi, "$1var(--armarius-justify, justify)");
}

/**
 * A cover page as calibre writes it, every book it converted having one: a drawing of one picture,
 * which asks to be stretched to the page (`preserveAspectRatio="none"`). It keeps its proportions,
 * as calibre does when asked to (`xMidYMid meet`, its other choice).
 */
function coverWhole(doc: Document) {
  for (const svg of doc.querySelectorAll("svg")) {
    const parts = [...svg.children].filter((el) => !["title", "desc"].includes(el.localName));
    if (svg.getAttribute("preserveAspectRatio")?.trim() === "none" && parts.length === 1 && parts[0].localName === "image") svg.setAttribute("preserveAspectRatio", "xMidYMid meet");
  }
}

/**
 * A page of a book with everything that could run code taken out: scripts, frames, plug-ins,
 * `on…` attributes, `javascript:` addresses. A book is content from anywhere; it only shows text
 * and pictures here. Nor does it ask the network for anything (session 75b): an address that leaves
 * the book is taken out of every attribute and style but a link's, so that whoever made the book
 * does not learn when it is read, nor from where. The book's own pictures stay.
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
  // (a sheet that would write the page anew, with what it likes in it; a sheet elsewhere)
  for (const node of [...doc.childNodes]) {
    if (node.nodeType !== 7 || node.nodeName !== "xml-stylesheet") continue;
    const said = node.nodeValue ?? "";
    if (!/type\s*=\s*["']text\/css["']/.test(said) || isFar(/href\s*=\s*["']([^"']*)["']/.exec(said)?.[1] ?? "")) node.remove();
  }
  for (const el of [...doc.querySelectorAll("style")]) if (el.textContent) el.textContent = justifyByChoice(cleanStyle(el.textContent));
  const drawing = (el: Element) => el.namespaceURI === "http://www.w3.org/2000/svg";
  for (const el of [...doc.querySelectorAll("*")]) {
    const link = el.localName === "a" || el.localName === "area";
    for (const attr of [...el.attributes]) {
      const name = attr.name.toLowerCase().replace(/^.*:/, "");
      if (name.startsWith("on") || (ADDRESSES.includes(name) && isCode(attr.value) && !(el.localName === "img" || el.localName === "image"))) el.removeAttributeNode(attr);
      else if (name === "ping" || (FETCHED.includes(name) && !(link && name === "href") && anyFar(attr.value, name.endsWith("srcset")))) el.removeAttributeNode(attr);
      // (a style, and a drawing's colours, masks and filters, which may name an address too)
      else if (name === "style" || (drawing(el) && attr.value.includes("("))) {
        const clean = justifyByChoice(cleanStyle(attr.value));
        if (clean !== attr.value) attr.value = clean;
      }
    }
  }
  coverWhole(doc);
  return new XMLSerializer().serializeToString(doc);
}

/** Has the engine clean every page of the book and its style sheets, and refuse its script files. */
export function guardBook(book: { transformTarget?: EventTarget }) {
  book.transformTarget?.addEventListener("data", (event) => {
    const detail = (event as CustomEvent<{ data: string | Blob | Promise<string | Blob>; type: string }>).detail;
    const type = String(detail.type ?? "");
    if (/^\s*text\/css/i.test(type)) {
      detail.data = Promise.resolve(detail.data).then(async (data) => (data ? justifyByChoice(cleanStyle(typeof data === "string" ? data : await data.text())) : data));
      return;
    }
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
