// What changed in the library, told to what shows it (session 25 of the audit): the question asks
// again, the lines are taken again, the filters' lists, the shelves, the counts of series and
// authors and the release watch are asked again, each when what it shows changed, not at each
// change of a book.

import { useEffect, useRef } from "react";
import type { Book } from "./types";
import { cycleOf } from "./library";

export type LibraryEvent =
  /** The whole library was answered: another library, or the same read again. */
  | { kind: "whole" }
  /** Books changed, or came (`was` absent): as the commands gave them back. */
  | { kind: "books"; changes: { was?: Book; now: Book }[] }
  /** Books that left the library. */
  | { kind: "gone"; ids: number[] };

export class LibraryEvents {
  private listeners = new Set<(event: LibraryEvent) => void>();

  listen(listener: (event: LibraryEvent) => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  emit(event: LibraryEvent) {
    for (const listener of [...this.listeners]) listener(event);
  }
}

/** Hears the library's events, with the handler of the latest drawing. */
export function useLibraryEvents(events: LibraryEvents, handler: (event: LibraryEvent) => void) {
  const latest = useRef(handler);
  useEffect(() => {
    latest.current = handler;
  });
  useEffect(() => events.listen((event) => latest.current(event)), [events]);
}

/** True when an event changes which books there are: the whole library, books come or gone. */
export function newBooks(event: LibraryEvent): boolean {
  return event.kind !== "books" || event.changes.some((c) => !c.was);
}

/** True when an event may change what these fields of the books hold (books come or gone included). */
export function touches(event: LibraryEvent, fields: (book: Book) => unknown): boolean {
  if (newBooks(event)) return true;
  if (event.kind !== "books") return false;
  return event.changes.some((c) => JSON.stringify(fields(c.was!)) !== JSON.stringify(fields(c.now)));
}

/** What the series and authors are made of: their names. */
export const GROUPED = (b: Book) => [b.series, b.authors, b.authorSort, cycleOf(b)?.value ?? null];

/** What the filters' lists count. */
export const COUNTED = (b: Book) => [b.read ?? null, b.finished ?? null, b.rating, b.tags, b.languages, b.formats, b.organized ?? false, b.pubdate, b.fields ?? null];
