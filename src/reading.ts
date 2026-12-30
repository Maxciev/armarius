// Reading a book inside Armarius: which books can be read here, what is remembered from one
// opening to the next, and how a page is dressed (paper, ink, size of the text, margins, the space
// between lines).

import { bookLanguageKeys } from "./library";
import type { Book } from "./types";

/** Where the reader is in one book (see `reading.rs`). */
export interface ReadingPlace {
  format: string;
  cfi?: string | null;
  fraction: number;
  at?: string;
  /** The name of the library's other computer that left it, when it is the latest; and the place this one had. */
  from?: string;
  here?: ReadingPlace;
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
  /** Opens the book's notes beside the page (`reader/NotesOver.tsx`). */
  notes?: boolean;
}

export type Paper = "eink" | "cream" | "night";
/** The white around the text: at the sides, above and under it. */
export type Margins = "narrow" | "usual" | "wide";
/** The space between the lines of a paragraph. */
export type Spacing = "tight" | "usual" | "loose";
/** The book's own typeface, one of seven chosen among those of printed books, one of two for Chinese, or one the computer has (`ReadingLook.ownFont`). */
export type ReadingFont = "book" | "garamond" | "baskerville" | "caslon" | "crimson" | "sourceSerif" | "literata" | "atkinson" | "song" | "wenkai" | "own";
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

/**
 * How a book whose pages do not flow (a comic, a PDF, an EPUB of pages) is shown, chosen for it
 * alone: what is not said is as the book says, or as it was before anything was chosen.
 */
export interface BookLook {
  /** One page, two, or two in a window wider than high. */
  pages?: PagesShown;
  /** Which way the pages turn. */
  direction?: Direction;
  /** The page fitted to the window when it says nothing, to its width, or so many times larger than the first. */
  fit?: "width" | number;
}

export type PagesShown = "one" | "two" | "auto";
export type Direction = "ltr" | "rtl";

export interface ReadingMemory {
  tabs: string[];
  active: string | null;
  places: Record<string, ReadingPlace>;
  look: ReadingLook;
  /** What was chosen for one book alone, by the name it is remembered under. */
  books: Record<string, BookLook>;
}

export const PAPERS: Paper[] = ["eink", "cream", "night"];
export const MARGINS: Margins[] = ["narrow", "usual", "wide"];
export const SPACINGS: Spacing[] = ["tight", "usual", "loose"];
export const FONTS: ReadingFont[] = ["book", "garamond", "baskerville", "caslon", "crimson", "sourceSerif", "literata", "atkinson", "song", "wenkai", "own"];

/**
 * Each typeface offered, as it is named and the family it sets (shipped with Armarius, see
 * readingFonts.ts), with the system's look-alikes after it. Chosen among the faces most set in
 * printed books: Garamond, Baskerville and Caslon, the classics; Crimson (after Minion and
 * Garamond) and Source Serif (after Fournier), from the same families; Literata, made for long
 * reading on screens; Atkinson Hyperlegible, a plain face drawn for readers who see poorly.
 *
 * Two for Chinese, which none of these draws: Source Han Serif (as Google names it, Noto Serif SC),
 * the "Song" of printed books, and LXGW WenKai, after the brush's "Kai". Both are drawn for Simplified
 * characters; one they lack is drawn by the system's nearest. (WenKai has no ‘ ’: Literata's, or the
 * system would draw an English apostrophe as wide as a Chinese character.)
 */
export const FONT_FACES: Record<Exclude<ReadingFont, "book" | "own">, { name: string; stack: string }> = {
  garamond: { name: "Garamond", stack: `"EB Garamond", Garamond, "Adobe Garamond Pro", serif` },
  baskerville: { name: "Baskerville", stack: `"Libre Baskerville", Baskerville, "Baskerville Old Face", serif` },
  caslon: { name: "Caslon", stack: `"Libre Caslon Text", "Adobe Caslon Pro", "Big Caslon", serif` },
  crimson: { name: "Crimson", stack: `"Crimson Pro", "Minion Pro", serif` },
  sourceSerif: { name: "Source Serif", stack: `"Source Serif 4", "Source Serif Pro", serif` },
  literata: { name: "Literata", stack: `"Literata", "Bookerly", "Sitka Text", Georgia, serif` },
  atkinson: { name: "Atkinson Hyperlegible", stack: `"Atkinson Hyperlegible Next", "Atkinson Hyperlegible", "Segoe UI", system-ui, sans-serif` },
  song: { name: "思源宋体", stack: `"Noto Serif SC", "Source Han Serif SC", "Songti SC", SimSun, serif` },
  wenkai: { name: "霞鹜文楷", stack: `"LXGW WenKai", "Literata", "Kaiti SC", KaiTi, serif` },
};

const CHINESE_FONTS: ReadingFont[] = ["song", "wenkai"];

/** The typefaces offered: those for Chinese to a book in Chinese, in a window in Simplified Chinese, and where one is in use. */
export function fontsFor(look: ReadingLook, book: Book, language: string): ReadingFont[] {
  const chinese = language === "zh-Hans" || CHINESE_FONTS.includes(look.font) || bookLanguageKeys(book).includes("zh");
  return chinese ? FONTS : FONTS.filter((font) => !CHINESE_FONTS.includes(font));
}

/** A choice remembered from before the seven typefaces: the classic one is Literata, the plain one Atkinson. */
const OLD_FONTS: Record<string, ReadingFont> = { serif: "literata", sans: "atkinson" };
export const SIZE_MIN = 70;
export const SIZE_MAX = 220;
export const SIZE_STEP = 10;
/** How many times larger than fitted to the window a page is made, one after the other. */
export const TIMES = [1.25, 1.5, 1.75, 2, 2.5, 3, 4] as const;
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

/** What was chosen for a book alone; what this version does not know is left out. */
export function readBookLook(raw: unknown): BookLook {
  const { pages, direction, fit } = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<keyof BookLook, unknown>>;
  return {
    ...(pages === "one" || pages === "two" || pages === "auto" ? { pages } : {}),
    ...(direction === "ltr" || direction === "rtl" ? { direction } : {}),
    ...(fit === "width" ? { fit } : typeof fit === "number" && fit > 1 ? { fit: Math.min(fit, TIMES[TIMES.length - 1]) } : {}),
  };
}

/** A page `times` larger than fitted to the window, made larger or smaller by a step. */
export function fitAfter(times: number, by: 1 | -1): BookLook["fit"] {
  // (as wide as the window may be a hair under a step)
  if (by > 0) return TIMES.find((step) => step > times + 0.01) ?? TIMES[TIMES.length - 1];
  return TIMES.filter((step) => step < times - 0.01).pop();
}

function readPlace(raw: unknown): ReadingPlace | null {
  const { format, cfi, fraction, at, from, here } = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<keyof ReadingPlace, unknown>>;
  if (typeof fraction !== "number" || !Number.isFinite(fraction)) return null;
  const place = { format: String(format ?? ""), cfi: typeof cfi === "string" ? cfi : null, fraction: Math.min(1, Math.max(0, fraction)), at: typeof at === "string" ? at : undefined };
  if (typeof from !== "string" || !from) return place;
  const before = readPlace(here);
  return { ...place, from, ...(before ? { here: before } : {}) };
}

/**
 * The places as the Rust side gives them again (another computer wrote its own: `places-changed`),
 * but for the books open in the reader: the page one is on is the latest there is.
 */
export function placesAgain(now: Record<string, ReadingPlace>, given: Record<string, ReadingPlace>, open: readonly string[]): Record<string, ReadingPlace> {
  return { ...given, ...Object.fromEntries(open.flatMap((key) => (now[key] ? [[key, now[key]]] : []))) };
}

export function readMemory(raw: unknown): ReadingMemory {
  const given = (raw && typeof raw === "object" ? raw : {}) as { tabs?: unknown; active?: unknown; places?: unknown; look?: unknown; books?: unknown };
  const tabs = Array.isArray(given.tabs) ? [...new Set(given.tabs.filter((tab): tab is string => typeof tab === "string" && tab !== ""))] : [];
  const places: Record<string, ReadingPlace> = {};
  if (given.places && typeof given.places === "object") {
    for (const [book, kept] of Object.entries(given.places)) {
      const place = readPlace(kept);
      if (place) places[book] = place;
    }
  }
  const books = Object.fromEntries(Object.entries(given.books && typeof given.books === "object" ? given.books : {}).map(([book, own]) => [book, readBookLook(own)]));
  return { tabs, active: typeof given.active === "string" && tabs.includes(given.active) ? given.active : null, places, look: readLook(given.look), books };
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
