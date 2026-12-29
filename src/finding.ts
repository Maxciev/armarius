// Finding books: what is typed in the search box, the filters that add up, and the shelves.
//
// In Armarius's own library the index does the searching and the ordering (`library_ask`, see
// `asking.ts` and `folder/find.rs`): every field of the cards, by field (`tag:`, `author:`…),
// forgiving a wrong letter. The window only asks and shows. `findLocally` is the plain search used
// where the index cannot answer (one that cannot be searched yet, the browser test mode), and by
// the reader's page.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, Gone, LibraryView } from "./types";
import { bookLanguageKeys, languageCounts, normalize, personOf, year } from "./library";
import { normalizeLanguage } from "./metadata/languages";
import i18n, { type TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { TO_READ } from "./readingLife";
import { sayFailed } from "./messages";
import { sayDone } from "./undo";
import type { KnownReader } from "./readers";
import { tidyFieldFilters, type FieldFilter } from "./ownFields";
import { newBooks, touches, useLibraryEvents, COUNTED, type LibraryEvents } from "./libraryEvents";

/** What narrows the books shown, beside what is typed. Every filter set must hold. */
export interface Filters {
  /** "unread": not finished (begun or not, set aside or not). */
  read?: "read" | "unread" | "reading" | "aside";
  /** In one of these languages. */
  languages?: string[];
  /** Carrying every one of these tags. */
  tags?: string[];
  /** Having one of these formats. */
  formats?: string[];
  /** Rated at least this many stars; 0: not rated. */
  rating?: number;
  /** From one of these publishers. */
  publishers?: string[];
  yearFrom?: number;
  yearTo?: number;
  /** Added in the last so many days. */
  addedDays?: number;
  organized?: boolean;
  /** On this e-reader (its key); NO_READER: on none. */
  reader?: string;
  /** In this series, its name as written (not a filter the user sets: a series' page asks it). */
  series?: string;
  /** In this cycle (an author's cycle shelf asks it). */
  cycle?: string;
  /** By this author (an author's shelf asks it). */
  author?: string;
  /** By the library's own fields (`ownFields.ts`), by their identity. */
  fields?: Record<string, FieldFilter>;
}

export const NO_READER = "none";

/** A word typed that the library holds nowhere, and the words looked for in its place. */
export interface Correction {
  typed: string;
  used: string[];
}

export interface Found {
  ids: number[];
  /** True when `ids` are in order of relevance. */
  ranked: boolean;
  corrected: Correction[];
  ms: number;
  /** (in the window) Answered by the plain search, without the index. */
  plain?: boolean;
}

export interface Count {
  value: string;
  books: number;
}

/** What the library holds that a filter can go by. */
export interface Facets {
  books: number;
  tags: Count[];
  formats: Count[];
  languages: Count[];
  publishers: Count[];
  yearFrom: number | null;
  yearTo: number | null;
  rated: number;
  read: number;
  reading: number;
  /** Set aside. */
  aside?: number;
  organized: number;
  /** The values of the library's own fields (a text, a list, a choice; "yes" and "no"), the forty most used of each; absent when they are not counted. */
  fields?: Record<string, Count[]>;
}

export interface ShelfSearch {
  query: string;
  filters: Filters;
}

export interface Shelf {
  id: string;
  name: string;
  /** "To read": the one shelf whose order is made by hand (`readingLife.ts`). */
  kind?: "toRead";
  /** The search of a smart shelf (it fills by itself); null for a shelf made by hand. */
  search: ShelfSearch | null;
  /** Shown in the menu. */
  pinned: boolean;
  /** The books on it now. */
  books: number[];
  created: string;
}

/** The filters without what is not set (an empty list, an empty box). */
export function tidy(filters: Filters): Filters {
  const out: Record<string, unknown> = {};
  for (const [key, given] of Object.entries(filters)) {
    const value: unknown = key === "fields" ? tidyFieldFilters(given as Filters["fields"]) : given;
    if (value === undefined || value === null || value === "" || (Array.isArray(value) && value.length === 0)) continue;
    if (typeof value === "number" && !Number.isFinite(value)) continue;
    out[key] = value;
  }
  return out as Filters;
}

/** How many filters are set (the two ends of the years count as one, each field of the library as one). */
export function filterCount(filters: Filters): number {
  const set = tidy(filters);
  return Object.keys(set).length - (set.yearFrom !== undefined && set.yearTo !== undefined ? 1 : 0) + (set.fields ? Object.keys(set.fields).length - 1 : 0);
}

/** True when something is asked: words typed, or a filter set. */
export function asking(query: string, filters: Filters): boolean {
  return query.trim() !== "" || filterCount(filters) > 0;
}

export function sameSearch(a: ShelfSearch, b: ShelfSearch): boolean {
  return a.query.trim() === b.query.trim() && JSON.stringify(sortedKeys(tidy(a.filters))) === JSON.stringify(sortedKeys(tidy(b.filters)));
}

/**
 * Whether the search in the library is still the one opened from a smart shelf: it stays so
 * while something is asked and the library is the page shown (a book's page opened above it
 * included). Emptied, or left for another page, it is the shelf's no more ("back" brings it
 * again, with its shelf).
 */
export function staysWithShelf(page: string, query: string, filters: Filters): boolean {
  return page === "library" && asking(query, filters);
}

/** The smart shelf "Update the shelf with this search" offers to change: the one the search came from, once it was changed. */
export function shelfToUpdate(from: Shelf | null, search: ShelfSearch | null): Shelf | null {
  return from?.search && search && !sameSearch(from.search, search) ? from : null;
}

function sortedKeys(filters: Filters): [string, unknown][] {
  return Object.entries(filters).sort(([a], [b]) => a.localeCompare(b));
}

/** Adds a value to a list, or takes it out when it is there. */
export function toggled<T>(list: T[] | undefined, value: T): T[] {
  const current = list ?? [];
  return current.includes(value) ? current.filter((v) => v !== value) : [...current, value];
}

// ---------------------------------------------------------------- Without the index

export interface Piece {
  negate: boolean;
  field: string | null;
  value: string;
  /** Typed between quotes: the words go together. */
  together: boolean;
}

/** What is typed, cut in pieces: words, "words kept together", field:value, -left out. */
export function pieces(query: string): Piece[] {
  const out: Piece[] = [];
  const text = query.replace(/[“”„«»]/g, '"');
  for (const m of text.matchAll(/(-(?=\S))?(?:([^\s":]+):(?="|\S))?(?:"([^"]*)"?|(\S+))/gu)) {
    const value = (m[3] ?? m[4] ?? "").trim();
    if (value) out.push({ negate: !!m[1], field: m[2] ? m[2].toLowerCase() : null, value, together: m[3] !== undefined });
  }
  return out;
}

/**
 * True when the text holds the words (both already normalized), each anywhere in it, inside a
 * word too: "olkien" finds Tolkien, a character finds a title written without spaces. Words kept
 * together ("…") must be found together.
 */
export function holds(text: string, words: string, together = false): boolean {
  if (together) return text.includes(words);
  return words.split(" ").every((word) => text.includes(word));
}

/**
 * Some names (a title, the authors, the series and the cycle) as the plain search reads them:
 * normalized, then each without its spaces, so that "leguin" finds "Le Guin" (as `with_joined`
 * in `folder/find.rs`; "le guin" found "LeGuin" already, inside a word).
 */
function withJoined(names: string[]): string {
  const each = names.map(normalize).filter(Boolean);
  const joined = each.filter((name) => name.includes(" ")).map((name) => name.replace(/ /g, ""));
  // (apart from the names by a sign no word holds: words kept together are not found astride)
  return joined.length ? `${each.join(" ")} | ${joined.join(" | ")}` : each.join(" ");
}

/** The fields the index alone knows: a book's line does not carry them. */
const INDEX_ONLY = new Set(["publisher", "isbn", "id", "summary", "about"]);

/**
 * True when what is asked needs what only the index knows (a publisher, an ISBN, a summary):
 * the plain search finds no book for it, and the page says why.
 */
export function asksIndexOnly(query: string, filters: Filters): boolean {
  return !!tidy(filters).publishers?.length || pieces(query).some((piece) => !!piece.field && INDEX_ONLY.has(piece.field));
}

/** "4", ">=4", "4+", "<3" against a number. */
export function compares(value: string, actual: number | null, same: (wanted: number, actual: number) => boolean): boolean | null {
  const m = /^(>=|<=|>|<)?\s*(\d+(?:[.,]\d+)?)(\+)?$/.exec(value.trim());
  if (!m) return null;
  const wanted = Number(m[2].replace(",", "."));
  if (actual === null) return false;
  const operator = m[1] ?? (m[3] ? ">=" : "=");
  return operator === ">=" ? actual >= wanted : operator === "<=" ? actual <= wanted : operator === ">" ? actual > wanted : operator === "<" ? actual < wanted : same(wanted, actual);
}

export const YES = ["yes", "true", "1", "y"];
export const NO = ["no", "false", "0", "n"];

/** How the library's own fields are answered without the index: what the two stand-ins give (`ownFieldsLocally.ts`). */
export interface OwnAnswers {
  passes: (book: Book, filters: Record<string, FieldFilter>) => boolean;
  /** Whether a book answers a piece that names a field; null when it names none. */
  answers: (book: Book, piece: Piece) => boolean | null;
  /** The texts of a book's fields, found by a word typed alone. */
  words: (book: Book) => string;
  facets: (books: readonly Book[]) => Record<string, Count[]>;
}

/** Whether a book answers one piece; null when the piece is not a field this search knows. */
function answers(book: Book, piece: Piece, now: number): boolean | null {
  const value = piece.value.toLowerCase();
  const stars = book.rating ? book.rating / 2 : null;
  const published = year(book) ? Number(year(book)) : null;
  const has = (text: string) => holds(normalize(text), normalize(piece.value), piece.together);
  const hasName = (names: string[]) => holds(withJoined(names), normalize(piece.value), piece.together);
  switch (piece.field) {
    case "title":
      return hasName([book.title]);
    case "author":
    case "authors":
      return hasName(book.authors);
    case "series":
    case "cycle":
      return hasName([book.series ?? "", ...book.customSeries.map((c) => c.value)]);
    case "tag":
    case "tags":
      return has(book.tags.join(" "));
    case "format":
      return book.formats.includes(piece.value.toUpperCase());
    case "lang":
    case "language":
      return bookLanguageKeys(book).includes(["none", "unknown"].includes(value) ? "und" : (normalizeLanguage(value) ?? value));
    case "rating":
      if (["none", "no", "0"].includes(value)) return stars === null;
      if (["any", "yes"].includes(value)) return stars !== null;
      return compares(value, stars, (wanted, actual) => actual >= wanted && actual < wanted + 1);
    case "read":
      if (value === "reading" || value === "aside") return book.read === value;
      if (value === "read" || YES.includes(value)) return book.read === "read";
      if (value === "unread" || NO.includes(value)) return book.read !== "read";
      return null;
    case "year": {
      const range = /^(\d{1,4})(?:\.\.|-)(\d{1,4})$/.exec(value);
      if (range) return published !== null && published >= Math.min(+range[1], +range[2]) && published <= Math.max(+range[1], +range[2]);
      return compares(value, published, (wanted, actual) => actual === wanted);
    }
    case "organized":
      return YES.includes(value) ? !!book.organized : NO.includes(value) ? !book.organized : null;
    case "added": {
      // "30d": in the last 30 days; "2026", "2026-11", "2026-11-23": then (as the index reads it)
      const days = /^(\d+)d$/.exec(value);
      if (days) return !!book.added && book.added >= new Date(now - Number(days[1]) * 86_400_000).toISOString();
      if (/^\d{4}(-\d{2}(-\d{2})?)?$/.test(value)) return !!book.added && book.added.startsWith(value);
      return null;
    }
    default:
      // the publisher, the ISBN, the summary: only the index knows them, so no book here answers
      return INDEX_ONLY.has(piece.field ?? "") ? false : null;
  }
}

function passes(book: Book, filters: Filters, onReader: Set<number> | null, addedSince: string | null): boolean {
  if (filters.read === "read" && book.read !== "read") return false;
  if (filters.read === "unread" && book.read === "read") return false;
  if ((filters.read === "reading" || filters.read === "aside") && book.read !== filters.read) return false;
  if (filters.languages?.length && !bookLanguageKeys(book).some((key) => filters.languages!.includes(key))) return false;
  if (filters.tags?.length && !filters.tags.every((tag) => book.tags.includes(tag))) return false;
  if (filters.formats?.length && !filters.formats.some((format) => book.formats.includes(format.toUpperCase()))) return false;
  if (filters.rating !== undefined && (filters.rating <= 0 ? !!book.rating : (book.rating ?? 0) < filters.rating * 2)) return false;
  const published = year(book) ? Number(year(book)) : null;
  if (filters.yearFrom !== undefined && (published === null || published < filters.yearFrom)) return false;
  if (filters.yearTo !== undefined && (published === null || published > filters.yearTo)) return false;
  if (addedSince && !(book.added && book.added >= addedSince)) return false;
  if (filters.organized !== undefined && !!book.organized !== filters.organized) return false;
  // (a book's line does not say who published it: no book is known to be from one of them)
  if (filters.publishers?.length) return false;
  if (onReader && onReader.has(book.id) !== (filters.reader !== NO_READER)) return false;
  if (filters.series !== undefined && book.series !== filters.series) return false;
  if (filters.cycle !== undefined && book.customSeries[0]?.value !== filters.cycle) return false;
  // (an author whatever way their name is written, as the index finds them: `person`)
  if (filters.author !== undefined && !book.authors.some((a) => personOf(a) === personOf(filters.author!))) return false;
  return true;
}

/**
 * The plain search, without the index: words in the title, the authors, the series, the cycle,
 * the tags and the formats, found anywhere in them; the fields a book's own line can answer; the
 * filters. The publisher, the ISBN and the summary are only known to the index: what asks for
 * them finds no book here (see `asksIndexOnly`). The window's one rule: the palette and the
 * reader's page go through it too.
 */
/** Each book's words, normalized once (a book changed is another object, and is read again). */
const WORDS = new WeakMap<Book, string>();

function everywhereIn(book: Book): string {
  let words = WORDS.get(book);
  if (words === undefined) {
    const names = [book.title, ...book.authors, book.series ?? "", ...book.customSeries.map((c) => c.value)];
    words = `${withJoined(names)} ${normalize([...book.tags, ...book.formats].join(" "))}`;
    WORDS.set(book, words);
  }
  return words;
}

export function findLocally(books: Book[], query: string, filters: Filters, readers: KnownReader[] = [], now = Date.now(), own?: OwnAnswers): number[] {
  const asked = pieces(query);
  const set = tidy(filters);
  const onReader = set.reader ? new Set(readers.filter((r) => set.reader === NO_READER || r.key === set.reader).flatMap((r) => r.books)) : null;
  const addedSince = set.addedDays !== undefined ? new Date(now - set.addedDays * 86_400_000).toISOString() : null;
  const out: number[] = [];
  for (const book of books) {
    if (!passes(book, set, onReader, addedSince)) continue;
    // (without the library's fields, a filter by one of them finds nothing)
    if (set.fields && !own?.passes(book, set.fields)) continue;
    let everywhere: string | null = null;
    const kept = asked.every((piece) => {
      let found = piece.field ? (answers(book, piece, now) ?? own?.answers(book, piece) ?? null) : null;
      if (found === null) {
        // words, wherever they are (a field that is not one is part of the words)
        everywhere ??= own ? `${everywhereIn(book)} ${own.words(book)}` : everywhereIn(book);
        const words = normalize(piece.field ? `${piece.field} ${piece.value}` : piece.value);
        found = words === "" ? !piece.negate : holds(everywhere, words, piece.together);
      }
      return found !== piece.negate;
    });
    if (kept) out.push(book.id);
  }
  return out;
}

/** What a filter can go by, counted in the window (no publishers: the index alone knows them). */
export function facetsLocally(books: Book[], own?: OwnAnswers): Facets {
  const count = (values: (book: Book) => string[]): Count[] => {
    const counts = new Map<string, number>();
    for (const book of books) for (const value of new Set(values(book))) counts.set(value, (counts.get(value) ?? 0) + 1);
    return [...counts].map(([value, n]) => ({ value, books: n })).sort((a, b) => b.books - a.books || a.value.localeCompare(b.value));
  };
  const years = books.map((b) => Number(year(b))).filter((y) => y > 0);
  return {
    books: books.length,
    tags: count((b) => b.tags),
    formats: count((b) => b.formats),
    languages: languageCounts(books).map((c) => ({ value: c.code, books: c.count })),
    publishers: [],
    yearFrom: years.length ? Math.min(...years) : null,
    yearTo: years.length ? Math.max(...years) : null,
    rated: books.filter((b) => b.rating).length,
    read: books.filter((b) => b.read === "read").length,
    reading: books.filter((b) => b.read === "reading").length,
    aside: books.filter((b) => b.read === "aside").length,
    organized: books.filter((b) => b.organized).length,
    ...(own ? { fields: own.facets(books) } : {}),
  };
}

// ---------------------------------------------------------------- In the window

/**
 * The longest the search waits after a key before it asks, while the answers are slow (a large
 * library) or none has come yet. The first key of words is not waited for (see `SearchLine`).
 */
export const TYPING_WAIT = 200;

/**
 * A key waits this many times what an answer takes, as the last answers said (`TYPING_WAIT` at
 * most). Once since session 43, which timed it in the window: twice had a word typed fast drawn
 * later at 100,000 books, and the first letter too.
 */
export const ANSWER_TIMES = 1;

interface Timers {
  set: (run: () => void, ms: number) => unknown;
  clear: (timer: unknown) => void;
  /** A clock in milliseconds, to time the answers. */
  now: () => number;
}

const WINDOW_TIMERS: Timers = {
  set: (run, ms) => setTimeout(run, ms),
  clear: (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>),
  now: () => performance.now(),
};

/**
 * What the search is asked, one question at a time. A word being typed is asked once the keys
 * stop for a moment (`wait`), but its first key at once (the box had no words: a letter typed
 * into it); anything else (a filter, the library changed) at once. One question is out at a time:
 * what is wanted meanwhile waits for its answer and is asked next, and an answer to anything but
 * what is wanted now is dropped, whatever order the answers come in. So the first key asked at
 * once costs the next keys nothing: they wait as before, and the newest replaces what waits.
 *
 * The moment waited follows how long the answers take, timed here from the question to its
 * answer: `ANSWER_TIMES` that, `longest` at most. A small library answers in a few milliseconds,
 * and each key is asked nearly at once; a large one takes longer, and a word typed is asked once
 * its keys stop. A slow answer counts at once, a quick one by halves, so that one quick answer
 * between slow ones does not bring back a question at each key.
 */
export class SearchLine<Args, Answer> {
  private wanted: { key: string; args: Args; timed: boolean } | null = null;
  private timer: unknown = null;
  private out = false;
  private queued = false;
  /**
   * How long an answer takes, as the last answers said; null before the first. (Not counted: the
   * answers `want` was told say nothing of how long words take.)
   */
  private takes: number | null = null;
  /** Whether what was wanted last had words: a key typed then is not the first of its words. */
  private words = false;

  constructor(
    private readonly ask: (args: Args) => Promise<Answer>,
    private readonly answered: (key: string, answer: Answer) => void,
    private readonly failed: (key: string, error: unknown) => void,
    private readonly longest = TYPING_WAIT,
    private readonly timers: Timers = WINDOW_TIMERS,
  ) {}

  /** How long a word being typed waits now after a key before it is asked. */
  get wait(): number {
    return this.takes === null ? this.longest : Math.min(this.longest, Math.round(ANSWER_TIMES * this.takes));
  }

  /**
   * What is asked now; `typing`: words being typed, asked once the keys stop, the first key of
   * words at once. `timed`: false for a question with no words (the list with no words at all,
   * answered in no time: counted, it would have every key asked; and a key typed after it is the
   * first of its words).
   */
  want(key: string, args: Args, typing: boolean, timed = true) {
    const first = typing && !this.words;
    this.words = timed;
    this.wanted = { key, args, timed };
    this.stopTimer();
    const wait = typing && !first ? this.wait : 0;
    if (wait > 0) this.timer = this.timers.set(() => this.go(), wait);
    else this.go();
  }

  /** Nothing is asked any more: what is out is dropped when it comes. */
  clear() {
    this.wanted = null;
    this.words = false;
    this.queued = false;
    this.stopTimer();
  }

  /** True while what is wanted has not been answered. */
  get awaiting(): boolean {
    return this.wanted !== null;
  }

  private stopTimer() {
    if (this.timer !== null) this.timers.clear(this.timer);
    this.timer = null;
  }

  private go() {
    this.timer = null;
    if (!this.wanted) return;
    if (this.out) {
      this.queued = true;
      return;
    }
    this.send(this.wanted);
  }

  private send(question: { key: string; args: Args; timed: boolean }) {
    this.out = true;
    this.queued = false;
    const asked = this.timers.now();
    this.ask(question.args).then(
      (answer) => {
        if (question.timed) this.timed(this.timers.now() - asked);
        this.settle(question, () => this.answered(question.key, answer));
      },
      (error) => this.settle(question, () => this.failed(question.key, error)),
    );
  }

  /** Notes how long an answer took (a question dropped meanwhile says it as well as another). */
  private timed(ms: number) {
    this.takes = this.takes === null ? ms : Math.max(ms, (this.takes + ms) / 2);
  }

  private settle(question: { key: string; args: Args; timed: boolean }, tell: () => void) {
    this.out = false;
    if (question === this.wanted) {
      this.wanted = null;
      tell();
      return;
    }
    // the same question asked again meanwhile, the books having changed: this answer is shown
    // until the next comes (a folder taken in changes them faster than an answer comes: else
    // nothing would be shown before its end)
    if (this.wanted && question.key === this.wanted.key) tell();
    if (this.queued && this.wanted) this.send(this.wanted);
  }
}

/**
 * What the library's filters can go by: asked when the library comes, and again when an event
 * says what they count changed (books come or gone, a book read, rated, tagged…), not at each
 * change of a book (a cover made, a title changed).
 */
export function useFacets(lib: LibraryView | null, events: LibraryEvents): Facets | null {
  const [facets, setFacets] = useState<Facets | null>(null);
  const turn = useRef(0);
  const hasLib = !!lib;
  if (!hasLib && facets) setFacets(null);
  // (what is out when the library goes is dropped; not when it comes: its first event has asked already)
  useEffect(() => {
    if (!hasLib) turn.current += 1;
  }, [hasLib]);
  useLibraryEvents(events, (event) => {
    if (!touches(event, COUNTED)) return;
    const mine = ++turn.current;
    invoke<Facets>("library_facets")
      .then((found) => {
        if (mine === turn.current) setFacets(found);
      })
      .catch(() => {
        // (the lists of an index that cannot be asked: none, until the library is read again)
        if (mine === turn.current) setFacets(null);
      });
  });
  return facets;
}

export interface Shelves {
  list: Shelf[];
  /** A new shelf: smart when a search is given, else made by hand with these books on it. */
  create: (name: string, search: ShelfSearch | null, books: number[]) => Promise<Shelf | null>;
  change: (id: string, change: { name?: string; pinned?: boolean; search?: ShelfSearch }) => Promise<Shelf | null>;
  /** Puts books on a shelf made by hand, or takes them off it. */
  put: (id: string, books: number[], on: boolean) => Promise<Shelf | null>;
  /** Puts a shelf's books in this order. */
  order: (id: string, books: number[]) => Promise<Shelf | null>;
  /** Removes a shelf: where its file went (`false` when it could not be removed). */
  remove: (id: string) => Promise<Gone | false>;
  /** Reads the shelves again (a gesture taken back changed one). */
  reload: () => void;
}

/**
 * The library's shelves (kept in its folder, see `folder/shelves.rs`). They are read when the
 * library comes, and again when an event says what they hold may have changed: books come or
 * gone, or a book changed while a smart shelf (which holds what its search finds now) is there.
 */
/**
 * Says what putting books on a shelf made by hand (or taking them off) did. A book the library's
 * index does not know is not put on it: that is said, not "Put on".
 */
export function sayPut(shelf: Shelf, asked: number[], on: boolean): void {
  const missed = on ? asked.filter((id) => !shelf.books.includes(id)).length : 0;
  if (!missed || missed < asked.length) void sayDone(i18n.t(on ? "shelves.added" : "shelves.takenOff", { name: shelf.name }));
  if (missed) sayFailed(i18n.t("shelves.notKnown", { name: shelf.name }));
}

/** The name "To read" has in its file, for a version of Armarius that does not know the shelf. */
const TO_READ_IN_FILE = "To read";
/** A shelf as it is shown: "To read" in the language of the window. */
export const shelfNamed = (shelf: Shelf, t: TFunction): Shelf => (shelf.kind === "toRead" && shelf.name === TO_READ_IN_FILE ? { ...shelf, name: t("readingLife.toRead") } : shelf);

export function useShelves(lib: LibraryView | null, events: LibraryEvents, onError: (error: unknown) => void): Shelves {
  const [kept, setList] = useState<Shelf[]>([]);
  // ("To read" is written so in its file: here, in the language shown)
  const { t } = useTranslation();
  const list = useMemo(() => kept.map((shelf) => shelfNamed(shelf, t)), [kept, t]);
  const turn = useRef(0);
  const hasLib = !!lib;
  if (!hasLib && list.length) setList([]);
  // (what is out when the library goes is dropped; not when it comes: its first event has asked already)
  useEffect(() => {
    if (!hasLib) turn.current += 1;
  }, [hasLib]);
  const smart = list.some((shelf) => !!shelf.search);
  /** Reads the shelves again; an answer older than a change made since is dropped. */
  const reload = useCallback(() => {
    const mine = ++turn.current;
    invoke<Shelf[]>("shelves")
      .then((found) => {
        if (mine === turn.current) setList(found);
      })
      .catch((e) => {
        if (mine === turn.current) sayFailed(i18n.t("said.shelvesNotRead"), e);
      });
  }, []);
  useLibraryEvents(events, (event) => {
    // (a book that became read leaves "To read" by itself: the Rust side takes it off)
    const left = event.kind === "books" && event.changes.some(({ now }) => now.read === "read" && list.some((shelf) => shelf.id === TO_READ && shelf.books.includes(now.id)));
    if (!newBooks(event) && !smart && !left) return;
    reload();
  });
  // (another computer changed a shelf, or two versions of one were put together)
  useEffect(() => {
    const listening = listen("shelves-changed", reload);
    return () => void listening.then((unlisten) => unlisten());
  }, [reload]);
  /** Runs a change and puts the shelf it gives back in its place in the list. */
  const settle = useCallback(
    async (command: string, args: Record<string, unknown>): Promise<Shelf | null> => {
      try {
        const shelf = await invoke<Shelf>(command, args);
        // (what is being read from the folder at this moment would be older than this)
        turn.current += 1;
        setList((shelves) => [...shelves.filter((s) => s.id !== shelf.id), shelf].sort((a, b) => normalize(a.name).localeCompare(normalize(b.name)) || a.id.localeCompare(b.id)));
        return shelfNamed(shelf, i18n.t);
      } catch (e) {
        onError(e);
        return null;
      }
    },
    [onError],
  );
  return useMemo(
    () => ({
      list,
      create: (name, search, books) => settle("shelf_create", { name, search: search ? { query: search.query.trim(), filters: tidy(search.filters) } : null, books }),
      change: (id, change) => settle("shelf_change", { id, change: change.search ? { ...change, search: { query: change.search.query.trim(), filters: tidy(change.search.filters) } } : change }),
      put: (id, books, on) => settle("shelf_put", { id, books, on }),
      order: (id, books) => settle("shelf_order", { id, books }),
      reload,
      remove: async (id) => {
        try {
          // (null: it was gone already, which is as good)
          const gone = (await invoke<Gone | null>("shelf_remove", { id })) ?? "systemBin";
          turn.current += 1;
          setList((shelves) => shelves.filter((s) => s.id !== id));
          return gone;
        } catch (e) {
          onError(e);
          return false;
        }
      },
    }),
    [list, settle, onError, reload],
  );
}
