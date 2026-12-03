// Finding books: what is typed in the search box, the filters that add up, and the shelves.
//
// In Armarius's own library the index does the searching (`library_find`, see `folder/find.rs`):
// every field of the cards, by field (`tag:`, `author:`…), forgiving a wrong letter. The window
// only asks and shows. `findLocally` is the plain search used where there is no index: a calibre
// library that is only read, and the browser test mode.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Book, LibraryView } from "./types";
import { bookLanguageKeys, languageCounts, normalize, year } from "./library";
import { normalizeLanguage } from "./metadata/languages";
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
}

/** What is typed, cut in pieces: words, "words kept together", field:value, -left out. */
export function pieces(query: string): Piece[] {
  const out: Piece[] = [];
  const text = query.replace(/[“”„«»]/g, '"');
  for (const m of text.matchAll(/(-(?=\S))?(?:([^\s":]+):(?="|\S))?(?:"([^"]*)"?|(\S+))/gu)) {
    const value = (m[3] ?? m[4] ?? "").trim();
    if (value) out.push({ negate: !!m[1], field: m[2] ? m[2].toLowerCase() : null, value });
  }
  return out;
}

/** True when every word begins a word of the text (both already normalized). */
function begins(text: string, words: string): boolean {
  const hay = ` ${text}`;
  return words.split(" ").every((word) => hay.includes(` ${word}`));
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
function answers(book: Book, piece: Piece): boolean | null {
  const value = piece.value.toLowerCase();
  const stars = book.rating ? book.rating / 2 : null;
  const published = year(book) ? Number(year(book)) : null;
  switch (piece.field) {
    case "title":
      return begins(normalize(book.title), normalize(piece.value));
    case "author":
    case "authors":
      return begins(normalize(book.authors.join(" ")), normalize(piece.value));
    case "series":
    case "cycle":
      return begins(normalize([book.series ?? "", ...book.customSeries.map((c) => c.value)].join(" ")), normalize(piece.value));
    case "tag":
    case "tags":
      return begins(normalize(book.tags.join(" ")), normalize(piece.value));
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
    default:
      return null;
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
  if (onReader && onReader.has(book.id) !== (filters.reader !== NO_READER)) return false;
  return true;
}

/**
 * The plain search, without the index: words in the title, the authors, the series, the cycle,
 * the tags and the formats; the fields a book's own line can answer; the filters. The publisher,
 * the ISBN and the summary are only known to the index.
 */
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
      let found = piece.field ? answers(book, piece) : null;
      if (found === null) {
        // words, wherever they are (a field that is not one is part of the words)
        everywhere ??= normalize([book.title, ...book.authors, book.series ?? "", ...book.customSeries.map((c) => c.value), ...book.tags, ...book.formats].join(" "));
        const words = normalize(piece.field ? `${piece.field} ${piece.value}` : piece.value);
        found = words === "" ? !piece.negate : begins(everywhere, words);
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
}

const EVERY_BOOK: Finding = { ids: null, ranked: false, corrected: [], pending: false };

/**
 * The books that answer what is typed and the filters. The index is asked again each time the
 * words, the filters or the library change; an answer that comes late never replaces a newer
 * one, and the answer before stays on screen until the new one is there.
 */
export function useFound(lib: LibraryView | null, query: string, filters: Filters, readers: KnownReader[]): Finding {
  const indexed = lib?.kind === "folder";
  const active = asking(query, filters);
  const key = JSON.stringify([query.trim(), sortedKeys(tidy(filters))]);
  // (with what it answers, to know whether it answers what is asked now)
  const [answer, setAnswer] = useState<(Found & { key: string }) | null>(null);
  const [failed, setFailed] = useState(false);
  const turn = useRef(0);
  useEffect(() => {
    const mine = ++turn.current;
    if (!lib || !indexed || !active) {
      // (the next search starts from the whole library, not from the answer to another one)
      setAnswer(null);
      return;
    }
    invoke<Found>("library_find", { query, filters: tidy(filters) })
      .then((found) => {
        if (mine !== turn.current) return;
        setAnswer({ ...found, key });
        setFailed(false);
      })
      .catch(() => {
        // (an index that cannot be searched yet: the plain search answers meanwhile)
        if (mine === turn.current) setFailed(true);
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lib, indexed, active, key]);
  const local = useMemo(
    () => (lib && active && (!indexed || failed) ? findLocally(lib.books, query, filters, readers) : null),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [lib, active, indexed, failed, key, readers],
  );
  return useMemo(() => {
    if (!lib || !active) return EVERY_BOOK;
    if (local) return { ids: local, ranked: false, corrected: [], pending: false };
    const pending = answer?.key !== key;
    // until the first answer is there, the books stay as they were
    return answer ? { ids: answer.ids, ranked: answer.ranked, corrected: answer.corrected, pending } : { ...EVERY_BOOK, pending };
  }, [lib, active, local, answer, key]);
}

/** What the library's filters can go by; asked again when the library changes. */
export function useFacets(lib: LibraryView | null): Facets | null {
  const [facets, setFacets] = useState<Facets | null>(null);
  const turn = useRef(0);
  useEffect(() => {
    const mine = ++turn.current;
    if (!lib) {
      setFacets(null);
      return;
    }
    if (lib.kind !== "folder") {
      setFacets(facetsLocally(lib.books));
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
  remove: (id: string) => Promise<boolean>;
}

/**
 * The library's shelves (kept in its folder, see `folder/shelves.rs`). They are read again when
 * the library changes: a smart shelf holds what its search finds now.
 */
export function useShelves(lib: LibraryView | null, onError: (error: unknown) => void): Shelves {
  const [list, setList] = useState<Shelf[]>([]);
  const turn = useRef(0);
  const here = lib?.kind === "folder";
  useEffect(() => {
    const mine = ++turn.current;
    if (!here) {
      setList([]);
      return;
    }
    invoke<Shelf[]>("shelves")
      .then((found) => {
        if (mine === turn.current) setList(found);
      })
      .catch(() => {});
  }, [lib, here]);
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
          await invoke("shelf_remove", { id });
          turn.current += 1;
          setList((shelves) => shelves.filter((s) => s.id !== id));
          return true;
        } catch (e) {
          onError(e);
          return false;
        }
      },
    }),
    [list, settle, onError],
  );
}
