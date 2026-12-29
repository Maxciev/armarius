// The questions the window asks the index from version 0.7 on (session 24 of the audit): the
// books of a list, in order (`library_ask`); the lines of some of them (`library_lines`); the
// list of series and the list of authors (`library_series`, `library_authors`). The Rust side
// answers them from the index (`src-tauri/src/folder/find.rs`); the two stand-ins
// (`testing/backend.ts`, `devMock.ts`) answer them here, from the books they hold: the window's
// plain search finds the books, and they are put in the index's orders. A list of questions and
// their answers, made by the Rust side, is checked on both sides (`testing/questions.json`).

import type { Book } from "./types";
import { findLocally, pieces, type Correction, type Filters, type OwnAnswers } from "./finding";
import { fieldIdOf, isFieldColumn, type FieldColumn } from "./ownFields";
import type { KnownReader } from "./readers";
import { authorNames, normalize, personOf, personsOf, seriesPlace } from "./library";

/**
 * The orders a list of books can be in: the wall's and the table's columns; "reading", an
 * author's books as a shelf shows them (the series first, each in its order, then the others,
 * oldest first), which has one way only.
 */
export const ORDERS = ["added", "title", "author", "published", "series", "cycle", "rating", "seriesIndex", "cycleIndex", "languages", "tags", "formats", "reading", "finished"] as const;
export type BuiltInOrder = (typeof ORDERS)[number];
/** One of Armarius's own orders, or a field of the library's (`ownFields.ts`). */
export type Order = BuiltInOrder | FieldColumn;

/** What the window asks for a list of books. */
export interface Question {
  query: string;
  filters: Filters;
  order: Order;
  descending: boolean;
  /** The best answers first while words are typed (when they find 10,000 books or fewer). */
  relevance: boolean;
  /** The language shown ("fr", "zh-Hant"): the index orders in it. Absent: as it orders now. */
  language?: string;
}

/** The answer: the books' numbers, in order. */
export interface Asked {
  ids: number[];
  /** In order of relevance, not in the order asked. */
  ranked: boolean;
  corrected: Correction[];
}

/** The version of the bytes' layout (see `readAsked`). */
export const ASKED_LAYOUT = 1;

/**
 * An answer to `library_ask`, from its bytes (all little-endian): the layout's version, how many
 * books, flags (1: ranked), each book's number on four bytes, then the words corrected as JSON
 * when there are some.
 */
export function readAsked(bytes: ArrayBuffer): Asked {
  const head = new DataView(bytes);
  const layout = head.getUint32(0, true);
  if (layout !== ASKED_LAYOUT) throw new Error(`answer of layout ${layout}, ${ASKED_LAYOUT} expected`);
  const count = head.getUint32(4, true);
  const ranked = (head.getUint32(8, true) & 1) === 1;
  const ids = Array.from(new Uint32Array(bytes, 12, count));
  const rest = bytes.byteLength > 12 + 4 * count ? new TextDecoder().decode(new Uint8Array(bytes, 12 + 4 * count)) : "";
  return { ids, ranked, corrected: rest ? (JSON.parse(rest) as Correction[]) : [] };
}

/** An answer as `library_ask` sends it: what the stand-ins answer. */
export function askedBytes(asked: Asked): ArrayBuffer {
  const corrected = asked.corrected.length ? new TextEncoder().encode(JSON.stringify(asked.corrected)) : new Uint8Array(0);
  const bytes = new ArrayBuffer(12 + 4 * asked.ids.length + corrected.length);
  const head = new DataView(bytes);
  head.setUint32(0, ASKED_LAYOUT, true);
  head.setUint32(4, asked.ids.length, true);
  head.setUint32(8, asked.ranked ? 1 : 0, true);
  new Uint32Array(bytes, 12, asked.ids.length).set(asked.ids);
  new Uint8Array(bytes, 12 + 4 * asked.ids.length).set(corrected);
  return bytes;
}

/** What the wall and the table draw of one book: the book, and the keys of the e-readers that held it. */
export interface Line extends Book {
  readers: string[];
}

/** What the window asks for the list of series or of authors. */
export interface GroupQuestion {
  query: string;
  /** "size": the most books first, then by name. */
  order: "name" | "size";
  language?: string;
  /** The rows from this one (0 when absent)… */
  from?: number;
  /** …and so many (every one when absent). */
  count?: number | null;
}

export interface SeriesLine {
  name: string;
  books: number;
  firstYear: number | null;
  lastYear: number | null;
  /** Its first three books, by number. */
  firsts: number[];
  /** Its first three authors, the one with the most books first. */
  authors: string[];
}

export interface AuthorLine {
  name: string;
  /** "Sanderson, Brandon": what the list is ordered by. */
  sort: string;
  books: number;
  series: number;
  firstYear: number | null;
  lastYear: number | null;
  /** Their first three books, in reading order. */
  firsts: number[];
}

/** One tag, as the Tags page shows it (`library_tags`). */
export interface TagLine {
  /** As the cards write it: a tag written with other capitals is another. */
  name: string;
  books: number;
  /** Three of its books, the last given to the index first. */
  firsts: number[];
}

/** What renaming a tag would do (`tag_renaming`): the books that have it, and those that have the new name already (more than 0: the two become one). */
export interface TagRenaming {
  books: number;
  joins: number;
}

/** Some rows of a list, and how many it has in all. */
export interface Listed<T> {
  total: number;
  rows: T[];
}

// ---------------------------------------------------------------- Answered here

/** What a book is ordered on, as the index keeps it (`book_order`). */
interface Columns {
  book: number;
  added: string | null;
  title: string;
  author: string;
  published: string | null;
  series: string | null;
  seriesIndex: number | null;
  /** its place in the series: its number, and one without a number after those that have one */
  seriesPlace: number | null;
  cycle: string | null;
  cycleIndex: number | null;
  rating: number | null;
  languages: string | null;
  tags: string | null;
  formats: string | null;
  /** the last day it was finished */
  finished: string | null;
  /** (the reading order's) 1 for a book in no series, which comes after the others */
  noSeries: number;
  /** (the reading order's) the date, the books with none last */
  publishedLast: string;
  year: number | null;
}

type Column = Exclude<keyof Columns, "year">;

/** Compared as the index compares their keys of order, in the language asked. */
const KEYED: Column[] = ["title", "author", "series", "cycle", "languages", "tags", "formats"];

function columns(book: Book): Columns {
  const series = book.series || null;
  const cycle = book.customSeries[0]?.value ? book.customSeries[0] : null;
  const year = book.pubdate ? Number(book.pubdate.slice(0, 4)) : NaN;
  return {
    book: book.id,
    added: book.added || null,
    title: book.sort || book.title,
    author: book.authorSort || book.authors.join(" & "),
    published: book.pubdate || null,
    series,
    seriesIndex: series ? book.seriesIndex : null,
    seriesPlace: series ? seriesPlace(book.seriesIndex, book.pubdate) : null,
    cycle: cycle?.value ?? null,
    cycleIndex: cycle?.index ?? null,
    rating: book.rating ?? null,
    // (the table's last columns, as it shows them)
    languages: book.languages.join(" ") || null,
    tags: book.tags.join(", ") || null,
    formats: book.formats.join(" ") || null,
    finished: book.finished ?? null,
    noSeries: series ? 0 : 1,
    publishedLast: book.pubdate || "9999",
    year: Number.isFinite(year) ? year : null,
  };
}

type Term = [Column, boolean];
interface Part {
  holds: (c: Columns) => boolean;
  terms: Term[];
}

/** The index's orders (`ordered` in `find.rs`): one part, or two when some books have nothing to be ordered by, which come last. */
function parts(order: BuiltInOrder, down: boolean): Part[] {
  const all = () => true;
  const some = (column: Column) => (c: Columns) => c[column] !== null;
  const none = (column: Column) => (c: Columns) => c[column] === null;
  const up = (...names: Column[]): Term[] => names.map((name) => [name, false]);
  switch (order) {
    case "added":
      return [
        {
          holds: some("added"),
          terms: [
            ["added", down],
            ["book", down],
          ],
        },
        { holds: none("added"), terms: [["book", down]] },
      ];
    case "title":
      return [{ holds: all, terms: [["title", down], ...up("author", "book")] }];
    case "author":
      return [{ holds: all, terms: [["author", down], ...up("series", "seriesPlace", "title", "book")] }];
    case "published":
      return [
        { holds: some("published"), terms: [["published", down], ...up("title", "book")] },
        { holds: none("published"), terms: up("title", "book") },
      ];
    case "series":
      return [
        { holds: some("series"), terms: [["series", down], ...up("seriesPlace", "title", "book")] },
        { holds: none("series"), terms: up("seriesPlace", "title", "book") },
      ];
    case "cycle":
      return [
        { holds: some("cycle"), terms: [["cycle", down], ...up("cycleIndex", "seriesPlace", "title", "book")] },
        { holds: none("cycle"), terms: up("cycleIndex", "seriesPlace", "title", "book") },
      ];
    case "rating":
    case "languages":
    case "tags":
    case "formats":
      return [
        { holds: some(order), terms: [[order, down], ...up("author", "series", "seriesPlace", "title", "book")] },
        { holds: none(order), terms: up("author", "series", "seriesPlace", "title", "book") },
      ];
    case "seriesIndex":
      return [
        { holds: some("seriesIndex"), terms: [["seriesIndex", down], ...up("series", "title", "book")] },
        { holds: none("seriesIndex"), terms: up("series", "title", "book") },
      ];
    case "cycleIndex":
      return [
        { holds: some("cycleIndex"), terms: [["cycleIndex", down], ...up("cycle", "seriesPlace", "title", "book")] },
        { holds: none("cycleIndex"), terms: up("cycle", "seriesPlace", "title", "book") },
      ];
    case "finished":
      return [
        { holds: some("finished"), terms: [["finished", down], ...up("title", "author", "book")] },
        { holds: none("finished"), terms: up("title", "author", "book") },
      ];
    case "reading":
      return [{ holds: all, terms: up("noSeries", "series", "seriesPlace", "publishedLast", "title", "book") }];
  }
}

function collator(language?: string) {
  return new Intl.Collator(language || "en", { sensitivity: "base", numeric: true });
}

/** Two texts as SQLite compares them (byte by byte). */
function plain(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

/** What a book is put in order on by a field of the library's: a list as it reads, no before yes; null for a field not filled. */
function ownValue(book: Book, id: string): string | number | null {
  const value = book.fields?.[id];
  return value === undefined ? null : typeof value === "boolean" ? Number(value) : Array.isArray(value) ? value.join(", ") : value;
}

/** The books in one of the index's orders. */
function inOrder(books: Book[], order: Order, descending: boolean, language?: string): number[] {
  const c = collator(language);
  const compare = (a: Columns, b: Columns, [name, down]: Term): number => {
    const x = a[name];
    const y = b[name];
    // (as SQLite: nothing before anything)
    const was =
      x === null || y === null ? Number(y === null) - Number(x === null) : typeof x === "number" ? x - (y as number) : KEYED.includes(name) ? c.compare(x, y as string) : plain(x, y as string);
    return down ? -was : was;
  };
  if (isFieldColumn(order)) {
    // (a book whose field is not filled comes last, both ways)
    const then: Term[] = (["author", "series", "seriesPlace", "title", "book"] as const).map((name) => [name, false]);
    const rest = (a: Columns, b: Columns) => then.reduce((so, term) => so || compare(a, b, term), 0);
    const rows = books.map((book) => ({ value: ownValue(book, fieldIdOf(order)), at: columns(book) }));
    const filled = rows.filter((row): row is { value: string | number; at: Columns } => row.value !== null);
    filled.sort((a, b) => {
      const was = typeof a.value === "number" && typeof b.value === "number" ? a.value - b.value : c.compare(String(a.value), String(b.value));
      return (descending ? -was : was) || rest(a.at, b.at);
    });
    const none = rows.filter((row) => row.value === null).sort((a, b) => rest(a.at, b.at));
    return [...filled, ...none].map((row) => row.at.book);
  }
  const all = books.map(columns);
  return parts(order, descending).flatMap((part) =>
    all
      .filter(part.holds)
      .sort((a, b) => part.terms.reduce((so, term) => so || compare(a, b, term), 0))
      .map((c) => c.book),
  );
}

/** A question answered from these books: the plain search, then the index's order. No word is corrected, and nothing is ranked. */
export function askLocally(books: Book[], readers: KnownReader[], question: Question, now = Date.now(), own?: OwnAnswers): Asked {
  const found = new Set(findLocally(books, question.query, question.filters, readers, now, own));
  const ids = inOrder(
    books.filter((b) => found.has(b.id)),
    question.order,
    question.descending,
    question.language,
  );
  return { ids, ranked: false, corrected: [] };
}

/** The lines of these books, in the order asked (a number not known has none). */
export function linesLocally(books: Book[], readers: KnownReader[], ids: number[]): Line[] {
  const byId = new Map(books.map((b) => [b.id, b]));
  const keys = [...readers].sort((a, b) => plain(a.key, b.key));
  return ids.flatMap((id) => {
    const book = byId.get(id);
    return book ? [{ ...book, readers: keys.filter((r) => r.books.includes(id)).map((r) => r.key) }] : [];
  });
}

/** The fields `find.rs` knows (`field`): what is typed with one is looked for in the books. */
const FIELDS = new Set([
  "title",
  "author",
  "authors",
  "series",
  "cycle",
  "tag",
  "tags",
  "publisher",
  "isbn",
  "id",
  "summary",
  "about",
  "format",
  "lang",
  "language",
  "rating",
  "read",
  "year",
  "organized",
  "added",
]);

/** What is typed on the page of a list: the plain words (and those not wanted), and the rest, written again. */
function groupWords(query: string): { words: [string, boolean][]; rest: string } {
  const words: [string, boolean][] = [];
  const rest: string[] = [];
  for (const piece of pieces(query)) {
    if (piece.field && FIELDS.has(piece.field)) {
      rest.push(`${piece.negate ? "-" : ""}${piece.field}:${piece.together ? `"${piece.value}"` : piece.value}`);
      continue;
    }
    const text = normalize(piece.field ? `${piece.field} ${piece.value}` : piece.value);
    for (const word of text.split(" ").filter(Boolean)) words.push([word, piece.negate]);
  }
  return { words, rest: rest.join(" ") };
}

/** As `named_by` in `find.rs`: the spaces do not count ("leguin" finds "Le Guin"). */
function namedBy(name: string, words: [string, boolean][]): boolean {
  const hay = normalize(name);
  const joined = hay.replace(/ /g, "");
  return words.every(([word, negate]) => (hay.includes(word) || joined.includes(word)) !== negate);
}

function years(own: Columns[]): [number | null, number | null] {
  const found = own.map((c) => c.year).filter((y): y is number => y !== null);
  return found.length ? [Math.min(...found), Math.max(...found)] : [null, null];
}

function page<T>(rows: T[], question: GroupQuestion): Listed<T> {
  const from = question.from ?? 0;
  return { total: rows.length, rows: rows.slice(from, question.count == null ? undefined : from + question.count) };
}

function groupOrder<T>(question: GroupQuestion, name: (row: T) => string, by: (row: T) => string, books: (row: T) => number): (a: T, b: T) => number {
  const c = collator(question.language);
  const byName = (a: T, b: T) => c.compare(by(a), by(b)) || plain(name(a), name(b));
  return question.order === "size" ? (a, b) => books(b) - books(a) || byName(a, b) : byName;
}

/** The series of these books, as `series_list` in `find.rs` answers. */
export function seriesLocally(books: Book[], question: GroupQuestion, now = Date.now()): Listed<SeriesLine> {
  const c = collator(question.language);
  const names = authorNames(books);
  const groups = new Map<string, Book[]>();
  for (const book of books) {
    if (!book.series) continue;
    const own = groups.get(book.series);
    if (own) own.push(book);
    else groups.set(book.series, [book]);
  }
  let rows: SeriesLine[] = [...groups].map(([name, own]) => {
    const cols = own.map(columns).sort((a, b) => (a.seriesPlace ?? 0) - (b.seriesPlace ?? 0) || c.compare(a.title, b.title) || a.book - b.book);
    // (its authors by who they are, each under the name their own row has)
    const counts = new Map<string, { books: number; first: number }>();
    for (const book of own) {
      for (const [person] of personsOf(book.authors)) {
        const was = counts.get(person);
        counts.set(person, { books: (was?.books ?? 0) + 1, first: Math.min(was?.first ?? Infinity, seriesPlace(book.seriesIndex, book.pubdate)) });
      }
    }
    const authors = [...counts]
      .map(([person, count]): [string, { books: number; first: number }] => [names.get(person) ?? person, count])
      .sort(([a, x], [b, y]) => y.books - x.books || x.first - y.first || plain(a, b))
      .slice(0, 3)
      .map(([author]) => author);
    const [firstYear, lastYear] = years(cols);
    return { name, books: own.length, firstYear, lastYear, firsts: cols.slice(0, 3).map((col) => col.book), authors };
  });
  if (question.query.trim()) {
    const { words, rest } = groupWords(question.query);
    const found = new Set(findLocally(books, question.query, {}, [], now));
    const byBooks = new Set(books.filter((b) => found.has(b.id) && b.series).map((b) => b.series));
    rows = rows.filter((row) => byBooks.has(row.name) || (words.length > 0 && !rest && namedBy(row.name, words)));
  }
  return page(
    rows.sort(
      groupOrder(
        question,
        (r) => r.name,
        (r) => r.name,
        (r) => r.books,
      ),
    ),
    question,
  );
}

/** "Brandon Sanderson" → "Sanderson, Brandon" (as `order::last_name_first`). */
function lastNameFirst(name: string): string {
  const parts = name.trim().split(/\s+/);
  return parts.length > 1 ? `${parts[parts.length - 1]}, ${parts.slice(0, -1).join(" ")}` : name;
}

/**
 * The authors of these books, as `author_list` in `find.rs` answers: an author is one whatever
 * the capitals of their name (`personOf`), under the name the most of their books give them.
 */
export function authorsLocally(books: Book[], question: GroupQuestion, now = Date.now()): Listed<AuthorLine> {
  const c = collator(question.language);
  const names = authorNames(books);
  const groups = new Map<string, Book[]>();
  for (const book of books) {
    for (const [person] of personsOf(book.authors)) {
      const own = groups.get(person);
      if (own) own.push(book);
      else groups.set(person, [book]);
    }
  }
  const reading = (a: Columns, b: Columns) =>
    Number(a.series === null) - Number(b.series === null) ||
    (a.series !== null && b.series !== null ? c.compare(a.series, b.series) : 0) ||
    (a.seriesPlace ?? 0) - (b.seriesPlace ?? 0) ||
    plain(a.published ?? "9999", b.published ?? "9999") ||
    c.compare(a.title, b.title) ||
    a.book - b.book;
  let rows: (AuthorLine & { person: string })[] = [...groups].map(([person, own]) => {
    const name = names.get(person) ?? person;
    // how they are filed: as a book of theirs alone files them, the one with the highest number
    const alone = own
      .filter((b) => b.authors.length === 1)
      .map(columns)
      .filter((col) => col.author);
    const sort = alone.length ? alone.reduce((a, b) => (b.book > a.book ? b : a)).author : lastNameFirst(name);
    const cols = own.map(columns).sort(reading);
    const [firstYear, lastYear] = years(cols);
    return { person, name, sort, books: own.length, series: new Set(cols.map((col) => col.series).filter(Boolean)).size, firstYear, lastYear, firsts: cols.slice(0, 3).map((col) => col.book) };
  });
  if (question.query.trim()) {
    const { words, rest } = groupWords(question.query);
    const found = rest ? new Set(findLocally(books, rest, {}, [], now)) : null;
    const byBooks = found ? new Set(books.filter((b) => found.has(b.id)).flatMap((b) => b.authors.map(personOf))) : null;
    rows = rows.filter((row) => namedBy(row.name, words) && (!byBooks || byBooks.has(row.person)));
  }
  rows.sort(
    groupOrder(
      question,
      (r) => r.name,
      (r) => r.sort,
      (r) => r.books,
    ),
  );
  return page(
    rows.map(({ name, sort, books, series, firstYear, lastYear, firsts }): AuthorLine => ({ name, sort, books, series, firstYear, lastYear, firsts })),
    question,
  );
}

/**
 * The tags of these books, as `tag_list` in `find.rs` answers: a tag as the cards write it, a word
 * by its name, a field by its books; three books of each, the last given to the index first, those
 * a card before it on the page shows left for others (among its last 24).
 */
export function tagsLocally(books: Book[], question: GroupQuestion, now = Date.now()): Listed<TagLine> {
  const groups = new Map<string, number[]>();
  for (const book of books) {
    for (const tag of new Set(book.tags)) {
      const own = groups.get(tag);
      if (own) own.push(book.id);
      else groups.set(tag, [book.id]);
    }
  }
  let rows: TagLine[] = [...groups].map(([name, ids]) => ({ name, books: ids.length, firsts: [...ids].sort((a, b) => b - a).slice(0, 24) }));
  if (question.query.trim()) {
    const { words, rest } = groupWords(question.query);
    const found = rest ? new Set(findLocally(books, rest, {}, [], now)) : null;
    const byBooks = found ? new Set(books.filter((b) => found.has(b.id)).flatMap((b) => b.tags)) : null;
    rows = rows.filter((row) => namedBy(row.name, words) && (!byBooks || byBooks.has(row.name)));
  }
  rows.sort(
    groupOrder(
      question,
      (r) => r.name,
      (r) => r.name,
      (r) => r.books,
    ),
  );
  const listed = page(rows, question);
  const shown = new Set<number>();
  for (const row of listed.rows) {
    const fresh = row.firsts.filter((id) => !shown.has(id)).slice(0, 3);
    const chosen = [...fresh, ...row.firsts.filter((id) => !fresh.includes(id))].slice(0, Math.min(3, row.firsts.length));
    for (const id of chosen) shown.add(id);
    row.firsts = chosen;
  }
  return listed;
}

/** A name as a card keeps it (`tidy_text` in `edit.rs`): no spaces at its ends, one between two words. */
export const tidyName = (name: string): string => name.split(/\s+/).filter(Boolean).join(" ");

/**
 * A book's tags with `from` renamed `to` (or made one with it), as `changed_by` in `edit.rs`
 * writes them: the new name in the old one's place, once. Null when the book has not `from`.
 */
export function tagsRenamed(tags: string[], from: string, to: string): string[] | null {
  const at = tags.indexOf(from);
  if (at < 0) return null;
  const kept = tags.filter((tag) => tag !== from);
  if (!kept.includes(to)) kept.splice(at, 0, to);
  return kept;
}

// ---------------------------------------------------------------- The wall grouped

/** What the wall can be grouped by (session 35 of the audit). */
export const GROUPINGS = ["series", "author", "tag", "year"] as const;
export type Grouping = (typeof GROUPINGS)[number];

/** One group of the wall: its name (null: the books with none, always last) and how many books it holds. */
export interface Group {
  name: string | null;
  count: number;
}

/**
 * The answer to a question grouped (`library_groups`): the groups in order, then the books of
 * each in turn, each group's in the question's order. A book with three tags is in three groups,
 * so `ids` holds it three times; `books` is how many books answer, each once.
 */
export interface Grouped {
  groups: Group[];
  ids: number[];
  books: number;
  ranked: boolean;
  corrected: Correction[];
}

/** The version of the grouped answer's bytes (see `readGrouped`). */
export const GROUPED_LAYOUT = 1;

/**
 * An answer to `library_groups`, from its bytes (all little-endian): the layout's version, how
 * many groups, how many numbers, flags (1: ranked), each group's count, the books' numbers group
 * after group, then JSON: the groups' names, how many books, the words corrected.
 */
export function readGrouped(bytes: ArrayBuffer): Grouped {
  const head = new DataView(bytes);
  const layout = head.getUint32(0, true);
  if (layout !== GROUPED_LAYOUT) throw new Error(`answer of layout ${layout}, ${GROUPED_LAYOUT} expected`);
  const g = head.getUint32(4, true);
  const n = head.getUint32(8, true);
  const ranked = (head.getUint32(12, true) & 1) === 1;
  const counts = new Uint32Array(bytes, 16, g);
  const ids = Array.from(new Uint32Array(bytes, 16 + 4 * g, n));
  const tail = JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 16 + 4 * (g + n)))) as { names: (string | null)[]; books: number; corrected: Correction[] };
  return { groups: tail.names.map((name, i) => ({ name, count: counts[i] })), ids, books: tail.books, ranked, corrected: tail.corrected };
}

/** A grouped answer as `library_groups` sends it: what the stand-ins answer. */
export function groupedBytes(grouped: Grouped): ArrayBuffer {
  const g = grouped.groups.length;
  const n = grouped.ids.length;
  const tail = new TextEncoder().encode(JSON.stringify({ names: grouped.groups.map((group) => group.name), books: grouped.books, corrected: grouped.corrected }));
  const bytes = new ArrayBuffer(16 + 4 * (g + n) + tail.length);
  const head = new DataView(bytes);
  head.setUint32(0, GROUPED_LAYOUT, true);
  head.setUint32(4, g, true);
  head.setUint32(8, n, true);
  head.setUint32(12, grouped.ranked ? 1 : 0, true);
  new Uint32Array(bytes, 16, g).set(grouped.groups.map((group) => group.count));
  new Uint32Array(bytes, 16 + 4 * g, n).set(grouped.ids);
  new Uint8Array(bytes, 16 + 4 * (g + n)).set(tail);
  return bytes;
}

/**
 * A question grouped, answered from these books as `groups` in `find.rs` answers it: the books
 * `askLocally` answers, in its order, each put in its groups (its series, each of its authors,
 * each of its tags, its year); the series and the tags by name, the authors as the list of
 * authors orders them, the years the newest first; the books in no group last.
 */
export function groupsLocally(books: Book[], readers: KnownReader[], question: Question, by: Grouping, now = Date.now(), own?: OwnAnswers): Grouped {
  const asked = askLocally(books, readers, question, now, own);
  const byId = new Map(books.map((b) => [b.id, b]));
  const names = authorNames(books);
  const of = (book: Book): string[] => {
    switch (by) {
      case "series":
        return book.series ? [book.series] : [];
      case "author":
        return personsOf(book.authors).map(([person]) => names.get(person) ?? person);
      case "tag":
        return [...new Set(book.tags.map((t) => t.trim()).filter(Boolean))];
      case "year": {
        const year = columns(book).year;
        return year === null ? [] : [String(year)];
      }
    }
  };
  const groups = new Map<string, number[]>();
  const none: number[] = [];
  for (const id of asked.ids) {
    const own = of(byId.get(id)!);
    if (!own.length) none.push(id);
    for (const name of own) {
      const books = groups.get(name);
      if (books) books.push(id);
      else groups.set(name, [id]);
    }
  }
  const c = collator(question.language);
  // (the authors in the order of their list: by the name they are filed under)
  const filed = by === "author" ? new Map(authorsLocally(books, { query: "", order: "name", language: question.language }, now).rows.map((row, at) => [row.name, at])) : null;
  const order = (a: string, b: string): number =>
    by === "year" ? Number(b) - Number(a) : filed ? (filed.get(a) ?? Infinity) - (filed.get(b) ?? Infinity) || plain(a, b) : c.compare(a, b) || plain(a, b);
  const named = [...groups.keys()].sort(order);
  const out: Group[] = named.map((name) => ({ name, count: groups.get(name)!.length }));
  const ids = named.flatMap((name) => groups.get(name)!);
  if (none.length) {
    out.push({ name: null, count: none.length });
    ids.push(...none);
  }
  return { groups: out, ids, books: asked.ids.length, ranked: asked.ranked, corrected: asked.corrected };
}
