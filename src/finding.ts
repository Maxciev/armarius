// Finding books: what is typed in the search box, the filters that add up, and the shelves.
//
// In Armarius's own library the index does the searching (`library_find`, see `folder/find.rs`):
// every field of the cards, by field (`tag:`, `author:`…), forgiving a wrong letter. The window
// only asks and shows. `findLocally` is the plain search used where the index cannot answer (one
// that cannot be searched yet, the browser test mode), and by the palette and the reader's page.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Book, Gone, LibraryView } from "./types";
import { bookLanguageKeys, languageCounts, normalize, year } from "./library";
import { normalizeLanguage } from "./metadata/languages";
import i18n from "i18next";
import { say, sayFailed } from "./messages";
import type { KnownReader } from "./readers";

/** What narrows the books shown, beside what is typed. Every filter set must hold. */
export interface Filters {
  /** "unread": not finished (begun or not). */
  read?: "read" | "unread" | "reading";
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
  organized: number;
}

export interface ShelfSearch {
  query: string;
  filters: Filters;
}

export interface Shelf {
  id: string;
  name: string;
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
  for (const [key, value] of Object.entries(filters)) {
    if (value === undefined || value === null || value === "" || (Array.isArray(value) && value.length === 0)) continue;
    if (typeof value === "number" && !Number.isFinite(value)) continue;
    out[key] = value;
  }
  return out as Filters;
}

/** How many filters are set (the two ends of the years count as one). */
export function filterCount(filters: Filters): number {
  const set = tidy(filters);
  return Object.keys(set).length - (set.yearFrom !== undefined && set.yearTo !== undefined ? 1 : 0);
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

interface Piece {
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
function compares(value: string, actual: number | null, same: (wanted: number, actual: number) => boolean): boolean | null {
  const m = /^(>=|<=|>|<)?\s*(\d+(?:[.,]\d+)?)(\+)?$/.exec(value.trim());
  if (!m) return null;
  const wanted = Number(m[2].replace(",", "."));
  if (actual === null) return false;
  const operator = m[1] ?? (m[3] ? ">=" : "=");
  return operator === ">=" ? actual >= wanted : operator === "<=" ? actual <= wanted : operator === ">" ? actual > wanted : operator === "<" ? actual < wanted : same(wanted, actual);
}

const YES = ["yes", "true", "1", "y"];
const NO = ["no", "false", "0", "n"];

/** Whether a book answers one piece; null when the piece is not a field this search knows. */
function answers(book: Book, piece: Piece, now: number): boolean | null {
  const value = piece.value.toLowerCase();
  const stars = book.rating ? book.rating / 2 : null;
  const published = year(book) ? Number(year(book)) : null;
  const has = (text: string) => holds(normalize(text), normalize(piece.value), piece.together);
  switch (piece.field) {
    case "title":
      return has(book.title);
    case "author":
    case "authors":
      return has(book.authors.join(" "));
    case "series":
    case "cycle":
      return has([book.series ?? "", ...book.customSeries.map((c) => c.value)].join(" "));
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
      if (value === "reading") return book.read === "reading";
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
  if (filters.read === "reading" && book.read !== "reading") return false;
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
    words = normalize([book.title, ...book.authors, book.series ?? "", ...book.customSeries.map((c) => c.value), ...book.tags, ...book.formats].join(" "));
    WORDS.set(book, words);
  }
  return words;
}

export function findLocally(books: Book[], query: string, filters: Filters, readers: KnownReader[] = [], now = Date.now()): number[] {
  const asked = pieces(query);
  const set = tidy(filters);
  const onReader = set.reader ? new Set(readers.filter((r) => set.reader === NO_READER || r.key === set.reader).flatMap((r) => r.books)) : null;
  const addedSince = set.addedDays !== undefined ? new Date(now - set.addedDays * 86_400_000).toISOString() : null;
  const out: number[] = [];
  for (const book of books) {
    if (!passes(book, set, onReader, addedSince)) continue;
    let everywhere: string | null = null;
    const kept = asked.every((piece) => {
      let found = piece.field ? answers(book, piece, now) : null;
      if (found === null) {
        // words, wherever they are (a field that is not one is part of the words)
        everywhere ??= everywhereIn(book);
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
export function facetsLocally(books: Book[]): Facets {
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
    organized: books.filter((b) => b.organized).length,
  };
}

// ---------------------------------------------------------------- In the window

export interface Finding {
  /** The books that answer, in the order found; null when nothing is asked (every book). */
  ids: number[] | null;
  /** True when `ids` are in order of relevance. */
  ranked: boolean;
  corrected: Correction[];
  /** True while the index's answer to what is asked now has not come: the books shown are older. */
  pending: boolean;
  /** Answered by the plain search, without the index (see `asksIndexOnly`). */
  plain: boolean;
}

const EVERY_BOOK: Finding = { ids: null, ranked: false, corrected: [], pending: false, plain: false };

/**
 * The longest the search waits after a key before it asks: the time between two keys typed. It
 * waits that long while the answers are slow (a large library), and before the first answer.
 */
export const TYPING_WAIT = 200;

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
 * stop for a moment (`wait`); anything else (a filter, the library changed) at once. One question
 * is out at a time: what is wanted meanwhile waits for its answer and is asked next, and an
 * answer to anything but what is wanted now is dropped, whatever order the answers come in.
 *
 * The moment waited follows how long the answers take, timed here from the question to its
 * answer: twice that, `longest` at most. A small library answers in a few milliseconds, and each
 * key is asked nearly at once; a large one takes hundreds for a letter, and a word typed is asked
 * once its keys stop. A slow answer counts at once, a quick one by halves, so that one quick
 * answer between slow ones does not bring back a question at each key.
 */
export class SearchLine<Args, Answer> {
  private wanted: { key: string; args: Args } | null = null;
  private timer: unknown = null;
  private out = false;
  private queued = false;
  /** How long an answer takes, as the last answers said; null before the first. */
  private takes: number | null = null;

  constructor(
    private readonly ask: (args: Args) => Promise<Answer>,
    private readonly answered: (key: string, answer: Answer) => void,
    private readonly failed: (key: string, error: unknown) => void,
    private readonly longest = TYPING_WAIT,
    private readonly timers: Timers = WINDOW_TIMERS,
  ) {}

  /** How long a word being typed waits now after a key before it is asked. */
  get wait(): number {
    return this.takes === null ? this.longest : Math.min(this.longest, Math.round(2 * this.takes));
  }

  /** What is asked now; `typing`: words being typed, asked once the keys stop. */
  want(key: string, args: Args, typing: boolean) {
    this.wanted = { key, args };
    this.stopTimer();
    const wait = typing ? this.wait : 0;
    if (wait > 0) this.timer = this.timers.set(() => this.go(), wait);
    else this.go();
  }

  /** Nothing is asked any more: what is out is dropped when it comes. */
  clear() {
    this.wanted = null;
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

  private send(question: { key: string; args: Args }) {
    this.out = true;
    this.queued = false;
    const asked = this.timers.now();
    this.ask(question.args).then(
      (answer) => {
        this.timed(this.timers.now() - asked);
        this.settle(question, () => this.answered(question.key, answer));
      },
      (error) => this.settle(question, () => this.failed(question.key, error)),
    );
  }

  /** Notes how long an answer took (a question dropped meanwhile says it as well as another). */
  private timed(ms: number) {
    this.takes = this.takes === null ? ms : Math.max(ms, (this.takes + ms) / 2);
  }

  private settle(question: { key: string; args: Args }, tell: () => void) {
    this.out = false;
    if (question === this.wanted) {
      this.wanted = null;
      tell();
    } else if (this.queued && this.wanted) this.send(this.wanted);
  }
}

/**
 * The books that answer what is typed and the filters. The index is asked again each time the
 * words, the filters or the library change, a moment after the last key when words are typed
 * (as long as the answers take, see `SearchLine`); an answer that comes late never replaces a
 * newer one, and the answer before stays on screen, marked as awaited (`pending`), until the new
 * one is there. When the index cannot be searched yet the plain search answers, after the same
 * wait: it is timed as the index is (its `ms` says 0, but it is not free in the window).
 */
export function useFound(lib: LibraryView | null, query: string, filters: Filters, readers: KnownReader[]): Finding {
  const active = asking(query, filters);
  const filtersKey = JSON.stringify(sortedKeys(tidy(filters)));
  const key = JSON.stringify([query.trim(), filtersKey]);
  // (with what it answers, to know whether it answers what is asked now)
  const [answer, setAnswer] = useState<(Found & { key: string }) | null>(null);
  // what the questions need at the moment they are asked
  const now = useRef({ lib, readers, failed: false });
  // eslint-disable-next-line react-hooks/refs -- what the questions need when they are asked, for answers that come later
  now.current.lib = lib;
  // eslint-disable-next-line react-hooks/refs -- the readers known, for the same answers
  now.current.readers = readers;
  const line = useRef<SearchLine<{ query: string; filters: Filters }, Found> | null>(null);
  line.current ??= new SearchLine(
    async (args) => {
      const { lib: current, readers: known, failed } = now.current;
      const plain = (): Found => ({ ids: current ? findLocally(current.books, args.query, args.filters, known) : [], ranked: false, corrected: [], ms: 0, plain: true });
      if (!current || failed) return plain();
      try {
        return await invoke<Found>("library_find", args);
      } catch {
        // (an index that cannot be searched yet: the plain search answers until the library changes)
        now.current.failed = true;
        return plain();
      }
    },
    (answered, found) => setAnswer({ ...found, key: answered }),
    () => {},
  );
  useEffect(() => () => line.current?.clear(), []);
  // what was asked last: only the words changed, and they are being typed
  const before = useRef({ lib, filtersKey, query: query.trim() });
  useEffect(() => {
    const was = before.current;
    before.current = { lib, filtersKey, query: query.trim() };
    if (was.lib !== lib) now.current.failed = false;
    if (!lib || !active) {
      line.current!.clear();
      // (the next search starts from the whole library, not from the answer to another one)
      // eslint-disable-next-line react-hooks/set-state-in-effect -- no library, or nothing asked: the answer to the question before goes
      setAnswer(null);
      return;
    }
    const typing = was.lib === lib && was.filtersKey === filtersKey && was.query !== query.trim();
    line.current!.want(key, { query: query.trim(), filters: tidy(filters) }, typing);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `key` holds the words and the filters: asked again when it changes
  }, [lib, active, key]);
  return useMemo(() => {
    if (!lib || !active) return EVERY_BOOK;
    const pending = answer?.key !== key;
    // until the first answer is there, the books stay as they were
    return answer ? { ids: answer.ids, ranked: answer.ranked, corrected: answer.corrected, pending, plain: !!answer.plain } : { ...EVERY_BOOK, pending };
  }, [lib, active, answer, key]);
}

/** What the library's filters can go by; asked again when the library changes. */
export function useFacets(lib: LibraryView | null): Facets | null {
  const [facets, setFacets] = useState<Facets | null>(null);
  const turn = useRef(0);
  useEffect(() => {
    const mine = ++turn.current;
    if (!lib) {
      // eslint-disable-next-line react-hooks/set-state-in-effect -- no library, no filters
      setFacets(null);
      return;
    }
    invoke<Facets>("library_facets")
      .then((found) => {
        if (mine === turn.current) setFacets(found);
      })
      .catch(() => {
        if (mine === turn.current) setFacets(facetsLocally(lib.books));
      });
  }, [lib]);
  return facets;
}

export interface Shelves {
  list: Shelf[];
  /** A new shelf: smart when a search is given, else made by hand with these books on it. */
  create: (name: string, search: ShelfSearch | null, books: number[]) => Promise<Shelf | null>;
  change: (id: string, change: { name?: string; pinned?: boolean; search?: ShelfSearch }) => Promise<Shelf | null>;
  /** Puts books on a shelf made by hand, or takes them off it. */
  put: (id: string, books: number[], on: boolean) => Promise<Shelf | null>;
  /** Removes a shelf: where its file went (`false` when it could not be removed). */
  remove: (id: string) => Promise<Gone | false>;
}

/**
 * The library's shelves (kept in its folder, see `folder/shelves.rs`). They are read again when
 * the library changes: a smart shelf holds what its search finds now.
 */
/**
 * Says what putting books on a shelf made by hand (or taking them off) did. A book the library's
 * index does not know is not put on it: that is said, not "Put on".
 */
export function sayPut(shelf: Shelf, asked: number[], on: boolean): void {
  const missed = on ? asked.filter((id) => !shelf.books.includes(id)).length : 0;
  if (!missed || missed < asked.length) say(i18n.t(on ? "shelves.added" : "shelves.takenOff", { name: shelf.name }));
  if (missed) sayFailed(i18n.t("shelves.notKnown", { name: shelf.name }));
}

export function useShelves(lib: LibraryView | null, onError: (error: unknown) => void): Shelves {
  const [list, setList] = useState<Shelf[]>([]);
  const turn = useRef(0);
  useEffect(() => {
    const mine = ++turn.current;
    if (!lib) {
      // eslint-disable-next-line react-hooks/set-state-in-effect -- no library, no shelves
      setList([]);
      return;
    }
    invoke<Shelf[]>("shelves")
      .then((found) => {
        if (mine === turn.current) setList(found);
      })
      .catch((e) => {
        if (mine === turn.current) sayFailed(i18n.t("said.shelvesNotRead"), e);
      });
  }, [lib]);
  /** Runs a change and puts the shelf it gives back in its place in the list. */
  const settle = useCallback(
    async (command: string, args: Record<string, unknown>): Promise<Shelf | null> => {
      try {
        const shelf = await invoke<Shelf>(command, args);
        // (what is being read from the folder at this moment would be older than this)
        turn.current += 1;
        setList((shelves) => [...shelves.filter((s) => s.id !== shelf.id), shelf].sort((a, b) => normalize(a.name).localeCompare(normalize(b.name)) || a.id.localeCompare(b.id)));
        return shelf;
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
    [list, settle, onError],
  );
}
