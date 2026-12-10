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

/** A series number in the current language (3, 2.5 → "2,5" in French). */
export function fmtIndex(index: number | null | undefined): string {
  if (index === null || index === undefined) return "";
  return new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2 }).format(index);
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
  return new Intl.NumberFormat(i18n.language, { style: "unit", unit, maximumFractionDigits: value < 10 ? 1 : 0 }).format(value);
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

function collator() {
  return new Intl.Collator(i18n.language, { sensitivity: "base", numeric: true });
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

/** The name an author is shown under, from their books: `name` itself when no book is theirs. */
export function authorName(books: Book[], name: string): string {
  const person = personOf(name);
  return authorNames(books.filter((b) => b.authors.some((a) => personOf(a) === person))).get(person) ?? name;
}

/** The series of these books; their authors under the names these books give them (`authorNames`). */
export function buildSeries(books: Book[]): SeriesInfo[] {
  const names = authorNames(books);
  const map = new Map<string, Book[]>();
  for (const book of books) {
    if (!book.series) continue;
    const list = map.get(book.series);
    if (list) list.push(book);
    else map.set(book.series, [book]);
  }
  const out: SeriesInfo[] = [];
  for (const [name, list] of map) {
    list.sort((a, b) => a.seriesIndex - b.seriesIndex || a.sort.localeCompare(b.sort));
    const counts = new Map<string, number>();
    for (const book of list) for (const [person] of personsOf(book.authors)) counts.set(person, (counts.get(person) ?? 0) + 1);
    const authors = [...counts.entries()].sort((a, b) => b[1] - a[1]).map(([person]) => names.get(person) ?? person);
    const years = list.map(year).filter(Boolean).sort();
    out.push({ name, books: list, authors, firstYear: years[0] ?? "", lastYear: years[years.length - 1] ?? "" });
  }
  return out;
}

export function sortSeries(series: SeriesInfo[], order: "size" | "name"): SeriesInfo[] {
  const c = collator();
  return order === "size" ? [...series].sort((a, b) => b.books.length - a.books.length || c.compare(a.name, b.name)) : [...series].sort((a, b) => c.compare(a.name, b.name));
}

export type SortKey = "added" | "title" | "author" | "pubdate";

export const SORT_KEYS: SortKey[] = ["added", "title", "author", "pubdate"];

/** Two dates written as ISO text, in their order (plain text order: no language's rules, many times faster on 100,000 books). */
function dateOrder(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

export function sortBooks(books: Book[], key: SortKey): Book[] {
  const list = [...books];
  const c = collator();
  switch (key) {
    case "added":
      return list.sort((a, b) => dateOrder(b.added ?? "", a.added ?? "") || b.id - a.id);
    case "title":
      return list.sort((a, b) => c.compare(a.sort, b.sort));
    case "author":
      return list.sort((a, b) => c.compare(a.authorSort, b.authorSort) || c.compare(a.series ?? "", b.series ?? "") || a.seriesIndex - b.seriesIndex || c.compare(a.sort, b.sort));
    case "pubdate":
      return list.sort((a, b) => dateOrder(a.pubdate ?? "9999", b.pubdate ?? "9999") || c.compare(a.sort, b.sort));
  }
}

export interface AuthorInfo {
  name: string;
  /** "Sanderson, Brandon": what the list is ordered by. */
  sort: string;
  /** The author's books, series first. */
  books: Book[];
  /** How many series they are in. */
  series: number;
}

/** "Brandon Sanderson" → "Sanderson, Brandon", for an author no book gives a sort name for. */
function lastNameFirst(name: string): string {
  const parts = name.trim().split(/\s+/);
  return parts.length > 1 ? `${parts[parts.length - 1]}, ${parts.slice(0, -1).join(" ")}` : name;
}

/**
 * The authors of the library and their books. An author is one whatever the capitals of their
 * name (`personOf`), under the name the most of their books give them (`authorNames`).
 */
export function buildAuthors(books: Book[]): AuthorInfo[] {
  const names = authorNames(books);
  const sorts = new Map<string, string>();
  const theirs = new Map<string, Book[]>();
  for (const book of books) {
    // (an author named twice on one book has it once)
    for (const [person] of personsOf(book.authors)) {
      // a book by this author alone knows how their name is filed
      if (book.authors.length === 1 && book.authorSort) sorts.set(person, book.authorSort);
      const own = theirs.get(person);
      if (!own) theirs.set(person, [book]);
      else own.push(book);
    }
  }
  const order = readingOrder();
  return [...theirs].map(([person, own]) => {
    const name = names.get(person) ?? person;
    own.sort(order);
    return { name, sort: sorts.get(person) || lastNameFirst(name), books: own, series: new Set(own.map((b) => b.series).filter(Boolean)).size };
  });
}

export function sortAuthors(authors: AuthorInfo[], order: "size" | "name"): AuthorInfo[] {
  const c = collator();
  return order === "size" ? [...authors].sort((a, b) => b.books.length - a.books.length || c.compare(a.sort, b.sort)) : [...authors].sort((a, b) => c.compare(a.sort, b.sort));
}

/** What a shelf gathers: the books of one author, or of one cycle. */
export type ShelfBy = "author" | "cycle";

/**
 * The books of an author or a cycle, in reading order: series together, then by number and date.
 * An author's: whatever the capitals their name is written with (`personOf`).
 */
export function shelfBooks(books: Book[], by: ShelfBy, name: string): Book[] {
  const c = collator();
  if (by === "cycle") {
    const place = (b: Book) => b.customSeries.find((x) => x.value === name)?.index ?? Number.MAX_VALUE;
    return books.filter((b) => b.customSeries.some((x) => x.value === name)).sort((a, b) => place(a) - place(b) || a.seriesIndex - b.seriesIndex || c.compare(a.sort, b.sort));
  }
  const person = personOf(name);
  return books.filter((b) => b.authors.some((a) => a === name || personOf(a) === person)).sort(readingOrder(c));
}

/** An author's books in reading order: the series first, each in its order; then the books on their own, oldest first. */
function readingOrder(c = collator()) {
  return (a: Book, b: Book) =>
    Number(!a.series) - Number(!b.series) ||
    c.compare(a.series ?? "", b.series ?? "") ||
    a.seriesIndex - b.seriesIndex ||
    dateOrder(a.pubdate ?? "9999", b.pubdate ?? "9999") ||
    c.compare(a.sort, b.sort);
}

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

/** What the search of "To organize" reads on a card: also the tags and the folder's name. */
export function cardSearchText(book: Book): SearchText {
  return searchText([book.title, ...book.authors, book.series ?? "", ...book.customSeries.map((c) => c.value), ...book.tags, book.path].join(" "));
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
    return i18n.t(`errors.${code}`, { detail: detail ?? "", defaultValue: `${code}: ${detail ?? ""}` });
  }
  return i18n.t("errors.internal", { detail: String(error) });
}
