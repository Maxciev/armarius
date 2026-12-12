// Books that are the same one made one (session 39 of the audit): the dialog that compares them
// field by field before, opened from "Duplicates" and from the menu of two books chosen.
//
// A small store, as `editBooks.ts`: the page or the menu opens the dialog with the books; it is
// drawn once, by `App.tsx` (`components/MergeBooks.tsx`).

import { useSyncExternalStore } from "react";
import type { Book } from "./types";

/** The books the dialog makes one: the one kept, and those that come into it. */
export interface Merging {
  keep: Book;
  others: Book[];
  /** Told once they are one (the page that opened it looks again). */
  done?: () => void;
}

let merging: Merging | null = null;
const watchers = new Set<() => void>();

function set(next: Merging | null) {
  merging = next;
  for (const tell of watchers) tell();
}

/**
 * Opens the dialog. Given two books and no other, the one kept is the one added first: its
 * folder, shelves and place on each e-reader stay; every field is chosen in the dialog anyway.
 */
export function mergeBooks(keep: Book, others: Book[] = [], done?: () => void): void {
  if (!others.length) return;
  set({ keep, others, done });
}

/** The two books chosen, the one added first kept. */
export function mergeTwo(books: readonly Book[]): void {
  if (books.length !== 2) return;
  const [a, b] = books[0].id <= books[1].id ? books : [books[1], books[0]];
  mergeBooks(a, [b]);
}

/** Closes the dialog. */
export function closeMerge(): void {
  set(null);
}

/** What the dialog makes one; null while it is closed. */
export function useMerging(): Merging | null {
  return useSyncExternalStore(
    (tell) => {
      watchers.add(tell);
      return () => watchers.delete(tell);
    },
    () => merging,
  );
}
