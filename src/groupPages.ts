// The lists of series, of authors and of tags (sessions 26 and 36 of the audit): asked of the index a page of rows
// at a time (`library_series`, `library_authors`, `library_tags` with `from` and `count`), as the grid scrolls,
// what is typed on the page with them (`tag:fantasy` finds the series that have a book with that
// tag). The rows asked are kept for as long as the question is the same; another question, or
// the library changed in what the lists are made of, and they are asked again.

import { useEffect, useMemo, useRef, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AuthorLine, GroupQuestion, Listed, SeriesLine, TagLine } from "./questions";
import { GROUPED, touches, useLibraryEvents, type LibraryEvents } from "./libraryEvents";

/** How many rows one question asks: a few screens of cards. */
export const GROUP_PAGE = 120;

export type GroupKind = "series" | "authors" | "tags";

/** What asks for a page of rows: the index in the application, something else in a test. */
export type AskRows<T> = (question: GroupQuestion) => Promise<Listed<T>>;

/** The rows of one list as they come, page by page. */
export class GroupPages<T> {
  private rows = new Map<number, T>();
  private asked = new Set<number>();
  private listeners = new Set<() => void>();
  private stamp = 0;
  /** How many rows the list has; null until the first page comes. */
  total: number | null = null;
  /** True when the index could not be asked. */
  failed = false;
  /** Changes when the question changes: what was out before is not kept. */
  private turn = 0;

  constructor(
    private ask: AskRows<T>,
    private question: Omit<GroupQuestion, "from" | "count">,
    private page = GROUP_PAGE,
  ) {}

  /** The row at this place, when it has come. */
  get(index: number): T | undefined {
    return this.rows.get(index);
  }

  /** The rows from `from` to `to` (included) are drawn, or soon: their pages are asked when they are not there. */
  need(from: number, to: number) {
    const last = this.total === null ? to : Math.min(to, this.total - 1);
    for (let start = Math.floor(Math.max(0, from) / this.page) * this.page; start <= last; start += this.page) this.askPage(start);
  }

  /** The library changed in what the list is made of: every page is asked again, the rows shown kept meanwhile. */
  again() {
    const pages = [...this.asked];
    this.turn += 1;
    this.asked.clear();
    for (const start of pages.length ? pages : [0]) this.askPage(start, true);
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  version = () => this.stamp;

  private askPage(start: number, again = false) {
    if (this.asked.has(start)) return;
    this.asked.add(start);
    const turn = this.turn;
    this.ask({ ...this.question, from: start, count: this.page }).then(
      (listed) => {
        if (turn !== this.turn) return;
        // (asked again: what came before on these places may be gone)
        if (again && listed.total !== this.total) for (const index of [...this.rows.keys()]) if (index >= listed.total) this.rows.delete(index);
        this.total = listed.total;
        this.failed = false;
        listed.rows.forEach((row, i) => this.rows.set(start + i, row));
        this.changed();
      },
      () => {
        if (turn !== this.turn) return;
        // (asked again when it is next needed)
        this.asked.delete(start);
        this.failed = true;
        this.total ??= 0;
        this.changed();
      },
    );
  }

  private changed() {
    this.stamp += 1;
    for (const listener of this.listeners) listener();
  }
}

const askSeries: AskRows<SeriesLine> = (question) => invoke<Listed<SeriesLine>>("library_series", { question });
const askAuthors: AskRows<AuthorLine> = (question) => invoke<Listed<AuthorLine>>("library_authors", { question });
const askTags: AskRows<TagLine> = (question) => invoke<Listed<TagLine>>("library_tags", { question });

/** What the list of tags is made of: each book's tags. */
const TAGGED = (b: { tags: string[] }) => b.tags;

/**
 * The list of series, of authors or of tags for what is typed and the order, page by page; asked
 * again when the library changes in what the lists are made of (a book's series, its authors, its
 * tags), not at each change of a book.
 */
export function useGroupPages(kind: "series", query: string, order: "name" | "size", language: string, events: LibraryEvents): GroupPages<SeriesLine>;
export function useGroupPages(kind: "authors", query: string, order: "name" | "size", language: string, events: LibraryEvents): GroupPages<AuthorLine>;
export function useGroupPages(kind: "tags", query: string, order: "name" | "size", language: string, events: LibraryEvents): GroupPages<TagLine>;
export function useGroupPages(kind: GroupKind, query: string, order: "name" | "size", language: string, events: LibraryEvents): GroupPages<SeriesLine> | GroupPages<AuthorLine> | GroupPages<TagLine> {
  const words = query.trim();
  const pages = useMemo(
    () =>
      kind === "series"
        ? new GroupPages(askSeries, { query: words, order, language })
        : kind === "authors"
          ? new GroupPages(askAuthors, { query: words, order, language })
          : new GroupPages(askTags, { query: words, order, language }),
    [kind, words, order, language],
  );
  // (the first page at once: the head says how many there are)
  useEffect(() => pages.need(0, 0), [pages]);
  const now = useRef(pages);
  useEffect(() => {
    now.current = pages;
  });
  useLibraryEvents(events, (event) => {
    // (words typed find by any field of the books: any change may change what they find)
    if (event.kind === "whole" || touches(event, kind === "tags" ? TAGGED : GROUPED) || (words && event.kind === "books")) now.current.again();
  });
  useSyncExternalStore(pages.subscribe, pages.version);
  return pages;
}
