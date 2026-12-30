import { convertFileSrc } from "@tauri-apps/api/core";
import i18n from "i18next";
import type { Book, LibraryView } from "./types";
import { normalizeLanguage } from "./metadata/languages";

/** Letters that are two letters for who types them: "coeur" finds "cœur" (as the index does). */
const TWO_LETTERS: Record<string, string> = { œ: "oe", æ: "ae", ß: "ss", ø: "o", đ: "d", ł: "l" };

/** Lower case, no accents or punctuation: used for search. Non-Latin scripts are kept. */
export function normalize(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[œæßøđł]/g, (letter) => TWO_LETTERS[letter])
    .replace(/[\s\p{P}\p{S}]+/gu, " ")
    .trim();
}

export function year(book: Book): string {
  return book.pubdate ? book.pubdate.slice(0, 4) : "";
}

/**
 * Where a book of a series stands in it: at its number; one without a number after every one
 * that has a number, the oldest first and those without a date last (`series_place` in
 * `folder/find.rs` is the same).
 */
export function seriesPlace(index: number | null | undefined, published: string | null | undefined): number {
  if (index !== null && index !== undefined) return index;
  const day = (published ?? "").replace(/[^0-9]/g, "").slice(0, 8);
  // ("1961" and "1961-05" are dates too: the first day there is in them)
  return 1e12 + (day.length >= 4 ? Number(day.padEnd(8, "0")) : 99_999_999);
}

/**
 * A series number in the current language (3, 2.5 → "2,5" in French); nothing for a book that has
 * none. It names a volume and counts nothing: 3199 is written without the separator of thousands.
 */
export function fmtIndex(index: number | null | undefined): string {
  if (index === null || index === undefined) return "";
  return new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2, useGrouping: false }).format(index);
}

/** The images a cover can be chosen from on this computer. */
export const IMAGE_EXTENSIONS = ["jpg", "jpeg", "png", "webp", "avif"];

let thumbsEpoch = 0;
/** Books whose cover changed since the thumbnails were last all fetched again: how many times. */
const thumbChanged = new Map<number, number>();

/** Call when covers changed on disk: thumbnails already shown are fetched again. */
export function bumpThumbs() {
  thumbsEpoch += 1;
  thumbChanged.clear();
}

/** Call when one book's cover may have changed: its thumbnail alone is fetched again. */
export function bumpThumb(id: number) {
  thumbChanged.set(id, (thumbChanged.get(id) ?? 0) + 1);
}

export function thumbUrl(lib: Pick<LibraryView, "thumbsDir" | "importedAt">, book: Book): string | null {
  if (!book.hasCover || !book.thumb) return null;
  const sep = lib.thumbsDir.includes("\\") ? "\\" : "/";
  const own = thumbChanged.get(book.id);
  return `${convertFileSrc(`${lib.thumbsDir}${sep}${book.thumb}`)}?v=${lib.importedAt}-${thumbsEpoch}${own ? `.${own}` : ""}`;
}

/** A file size in the current language: "3.7 GB", "850 MB". */
export function fmtBytes(bytes: number): string {
  const [value, unit] = bytes >= 1e9 ? [bytes / 1e9, "gigabyte"] : bytes >= 1e6 ? [bytes / 1e6, "megabyte"] : [bytes / 1e3, "kilobyte"];
  // (French puts a narrow space before the unit: beside a "1" it is not seen, "1Mo" beside "924 ko".
  // The space that does not break, at its usual width, reads the same after every figure)
  return new Intl.NumberFormat(i18n.language, { style: "unit", unit, maximumFractionDigits: value < 10 ? 1 : 0 }).format(value).replace(/\u202f/g, "\u00a0");
}

/** A duration in the current language: "45 sec", "3 min". */
export function fmtDuration(seconds: number): string {
  const [value, unit] = seconds >= 90 ? [Math.round(seconds / 60), "minute"] : [Math.max(1, Math.round(seconds)), "second"];
  return new Intl.NumberFormat(i18n.language, { style: "unit", unit, unitDisplay: "long" }).format(value);
}

/** The book's first "cycle" (calibre custom column of type series). */
export function cycleOf(book: Book) {
  return book.customSeries[0] ?? null;
}

export interface SeriesInfo {
  name: string;
  books: Book[];
  authors: string[];
  firstYear: string;
  lastYear: string;
}

export function yearRange(first: string, last: string): string {
  if (!first) return "";
  return first === last ? first : `${first}–${last}`;
}

/**
 * A series' page, from its books as the index answers them (`library_ask` with the series as a
 * filter, in the order of their numbers): its authors (each once, whatever way their name is
 * written, under the name the most of these books give them), the one with the most books first,
 * and the years of its first and last books.
 */
export function seriesInfo(name: string, books: Book[]): SeriesInfo {
  const names = authorNames(books);
  const counts = new Map<string, number>();
  for (const book of books) for (const [person] of personsOf(book.authors)) counts.set(person, (counts.get(person) ?? 0) + 1);
  const authors = [...counts.entries()].sort((a, b) => b[1] - a[1]).map(([person]) => names.get(person) ?? person);
  const years = books.map(year).filter(Boolean).sort();
  return { name, books, authors, firstYear: years[0] ?? "", lastYear: years[years.length - 1] ?? "" };
}

/**
 * Who an author is, whatever way their name is written: its letters and digits alone, in lower
 * case and without accents. "Ursula K. le Guin", "Ursula K Le Guin" and "Ursula K. LeGuin" are
 * one author, with one card among the authors and one place among a series' authors (`person` in
 * `folder/find.rs` is the same, and says what is not done).
 */
export function personOf(name: string): string {
  const letters = name
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[œæßøđł]/g, (letter) => TWO_LETTERS[letter])
    .replace(/[^\p{L}\p{N}]/gu, "");
  // (a name of nothing but signs is itself)
  return letters || name.toLowerCase();
}

/**
 * A book's authors with a name that holds several ("George R. R. Martin;Lisa Tuttle", "Ian
 * Edginton/D'Israeli") made each of them, as `split_authors` in `calibre.rs` reads a card (the
 * stand-in for development reads its books with it).
 */
export function splitAuthors(names: string[]): string[] {
  return names
    .flatMap((name) => name.split(/[;/]/))
    .map((name) => name.trim())
    .filter(Boolean);
}

/** Some authors, each once: who they are, and their name as it is written first. */
export function personsOf(authors: string[]): [person: string, name: string][] {
  if (authors.length === 1) return [[personOf(authors[0]), authors[0]]];
  const seen = new Set<string>();
  const out: [string, string][] = [];
  for (const name of authors) {
    const person = personOf(name);
    if (seen.has(person)) continue;
    seen.add(person);
    out.push([person, name]);
  }
  return out;
}

/**
 * The name each author of these books is shown under (by who they are, `personOf`): as the most
 * of their books write it, the first in plain order of those as many books write.
 */
export function authorNames(books: Book[]): Map<string, string> {
  const written = new Map<string, Map<string, number>>();
  for (const book of books) {
    for (const [person, name] of personsOf(book.authors)) {
      let ways = written.get(person);
      if (!ways) written.set(person, (ways = new Map()));
      ways.set(name, (ways.get(name) ?? 0) + 1);
    }
  }
  const names = new Map<string, string>();
  for (const [person, ways] of written) {
    let most: [string, number] | null = null;
    for (const way of ways) if (!most || way[1] > most[1] || (way[1] === most[1] && way[0] < most[0])) most = way;
    if (most) names.set(person, most[0]);
  }
  return names;
}

export type SortKey = "added" | "title" | "author" | "pubdate";

export const SORT_KEYS: SortKey[] = ["added", "title", "author", "pubdate"];

/** What a shelf gathers: the books of one author, or of one cycle. */
export type ShelfBy = "author" | "cycle";

/** The group of books whose language was never filled in. */
export const NO_LANGUAGE = "und";

/** The languages of a book, one code each ("fre" and "fra" → "fr"); a book with none is NO_LANGUAGE. */
export function bookLanguageKeys(book: Book): string[] {
  const keys = new Set<string>();
  for (const code of book.languages) {
    const lower = code.trim().toLowerCase();
    // a code the table does not know ("tlh") still makes its own group
    const key = normalizeLanguage(lower) ?? (["", "und", "mul", "zxx"].includes(lower) ? null : lower);
    if (key) keys.add(key);
  }
  return keys.size ? [...keys] : [NO_LANGUAGE];
}

export interface LanguageCount {
  code: string;
  count: number;
}

/** The languages found in a library, the most common first; "language unknown" always last. */
export function languageCounts(books: Book[]): LanguageCount[] {
  const counts = new Map<string, number>();
  for (const book of books) {
    for (const key of bookLanguageKeys(book)) counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return [...counts].map(([code, count]) => ({ code, count })).sort((a, b) => Number(a.code === NO_LANGUAGE) - Number(b.code === NO_LANGUAGE) || b.count - a.count || a.code.localeCompare(b.code));
}

/** Whether a book is in the chosen language; null is "all languages". */
export function inLanguage(book: Book, code: string | null): boolean {
  return code === null || bookLanguageKeys(book).includes(code);
}

/** A text ready for `wideMatch`: normalized, and the same without spaces. */
export interface SearchText {
  words: string;
  compact: string;
}

export function searchText(text: string): SearchText {
  const words = normalize(text);
  return { words, compact: words.replace(/ /g, "") };
}

/**
 * True when every word is in the text, spaces not counting: "dragon lance" finds "Dragonlance",
 * and "dragonlance" finds "Dragon Lance".
 */
export function wideMatch(text: SearchText, words: string[]): boolean {
  if (words.length === 0) return true;
  if (words.every((w) => text.words.includes(w) || text.compact.includes(w))) return true;
  return words.length > 1 && text.compact.includes(words.join(""));
}

/** Cycle colors: readable in light and dark themes, and distinct in lightness too. */
export const CYCLE_COLORS = ["#2263a0", "#c0661e", "#2f7a47", "#6a4fa3", "#9c3d3d", "#9a7b1c", "#1f7f86", "#a8467a"];

/** True for an error the user settles in Settings: a key that a source refused. */
export function isKeyError(error: unknown): boolean {
  return !!error && typeof error === "object" && "code" in error && (error as { code: string }).code === "hardcoverToken";
}

/** Turns an error from the Rust side ({ code, detail }) into a sentence in the user's language. */
export function errorMessage(error: unknown): string {
  if (error && typeof error === "object" && "code" in error) {
    const { code, detail } = error as { code: string; detail?: string };
    // (the limit comes in bytes, when the mail server or the reader's maker says one)
    if (code === "mailTooLarge") return Number(detail) > 0 ? i18n.t("errors.mailTooLarge", { detail: fmtBytes(Number(detail)) }) : i18n.t("errors.mailTooLargeNoLimit");
    // (the area an assistant was refused comes by its code)
    if (code === "connectorAreaOff") return i18n.t("errors.connectorAreaOff", { detail: i18n.t(`connector.areas.${detail}`, { defaultValue: detail ?? "" }) });
    return i18n.t(`errors.${code}`, { detail: detail ?? "", defaultValue: `${code}: ${detail ?? ""}` });
  }
  return i18n.t("errors.internal", { detail: String(error) });
}
