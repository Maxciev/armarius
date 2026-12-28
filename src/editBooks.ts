// Several books edited at once (session 34 of the audit): the change the dialog sends to
// `books_edit` (`folder/edit.rs`, `Change`), what it does to a book, and the dialog opened from the
// right-click menu, the bar of the books chosen and the key E.
//
// Plain functions and a small store, as `undo.ts`: the menu, the bar and the key each open the
// dialog with the books they act on; it is drawn once, by `App.tsx` (`components/EditBooks.tsx`).

import { useSyncExternalStore } from "react";
import { sameValue, withValues, type FieldChanges } from "./ownFields";
import type { Book } from "./types";

/** The same change for several books: a field left alone (null, or no tag named) is not written. */
export interface Change {
  tagsAdded: string[];
  tagsRemoved: string[];
  /** One series for all, numbered from `start` in the books' order; an empty name takes them out of their series. */
  series: { name: string; start: number } | null;
  authors: string[] | null;
  /** The language's code; empty for none. */
  language: string | null;
  /** Empty for none. */
  publisher: string | null;
  /** Stars, 0 to 5; 0 for none. */
  rating: number | null;
  /** The library's own fields (`ownFields.ts`): null empties one, one not named is left alone; absent when none is named. */
  fields?: FieldChanges;
}

export const NO_CHANGE: Change = { tagsAdded: [], tagsRemoved: [], series: null, authors: null, language: null, publisher: null, rating: null };

/** Armarius's own fields a change writes, as the dialog names them (keys of the translations, in its order); the library's are named by the user. */
export function fieldsOf(change: Change): string[] {
  const fields: string[] = [];
  if (change.tagsAdded.length || change.tagsRemoved.length) fields.push("book.formTags");
  if (change.series) fields.push("book.formSeries");
  if (change.authors?.length) fields.push("book.formAuthors");
  if (change.language !== null) fields.push("book.formLanguage");
  if (change.publisher !== null) fields.push("book.publisher");
  if (change.rating !== null) fields.push("book.rating");
  return fields;
}

const tidy = (text: string) => text.split(/\s+/).filter(Boolean).join(" ");

function tidyList(values: readonly string[]): string[] {
  const out: string[] = [];
  for (const value of values.map(tidy)) if (value && !out.includes(value)) out.push(value);
  return out;
}

/**
 * The book once the change is written into it, the `at`-th (from 0) of those changed, as the
 * Rust side writes it (`changed_by` in `folder/edit.rs`): what the dialog counts, and what the
 * two stand-ins do. The publisher is not on a book's line: it is written, not shown.
 */
export function applied(book: Book, change: Change, at: number): Book {
  const removed = tidyList(change.tagsRemoved);
  const tags = book.tags.filter((tag) => !removed.includes(tidy(tag)));
  for (const tag of tidyList(change.tagsAdded)) if (!tags.some((t) => tidy(t) === tag)) tags.push(tag);
  const next: Book = { ...book, tags: tags.length === book.tags.length && tags.every((t, i) => t === book.tags[i]) ? book.tags : tags };
  if (change.series) {
    const name = tidy(change.series.name);
    const start = Number.isFinite(change.series.start) ? change.series.start : 1;
    next.series = name || null;
    next.seriesIndex = name ? start + at : null;
  }
  const authors = change.authors ? tidyList(change.authors) : [];
  if (authors.length) next.authors = authors;
  if (change.language !== null) next.languages = tidyList([change.language]);
  if (change.rating !== null) next.rating = change.rating > 0 ? Math.round(Math.min(5, Math.max(0.5, change.rating)) * 2) : null;
  if (change.fields) {
    const fields = withValues(book.fields, change.fields);
    if (fields) next.fields = fields;
    else delete next.fields;
  }
  return next;
}

/** Whether the change leaves the book as it was (on its line; a publisher written counts as a change). */
export function unchanged(book: Book, change: Change, at: number): boolean {
  if (change.publisher !== null) return false;
  const next = applied(book, change, at);
  const same = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((x, i) => x === b[i]);
  return (
    same(next.tags, book.tags) &&
    next.series === book.series &&
    (!next.series || next.seriesIndex === book.seriesIndex) &&
    same(next.authors, book.authors) &&
    same(next.languages, book.languages) &&
    (next.rating ?? null) === (book.rating ?? null) &&
    Object.keys(change.fields ?? {}).every((id) => sameValue(next.fields?.[id], book.fields?.[id]))
  );
}

/** The tags the books have, each with how many of them have it: the most first, then by name. */
export function tagCounts(books: readonly Book[]): { tag: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const book of books) for (const tag of new Set(book.tags)) counts.set(tag, (counts.get(tag) ?? 0) + 1);
  return [...counts].map(([tag, count]) => ({ tag, count })).sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag));
}

/** The value every book shares, or null when they differ. */
export function shared<T>(books: readonly Book[], of: (book: Book) => T): T | null {
  if (!books.length) return null;
  const first = JSON.stringify(of(books[0]));
  return books.every((b) => JSON.stringify(of(b)) === first) ? of(books[0]) : null;
}

// ---- The dialog: which books it edits, while it is open.

let editing: readonly Book[] | null = null;
const watchers = new Set<() => void>();

function set(next: readonly Book[] | null) {
  editing = next;
  for (const tell of watchers) tell();
}

/** Opens the dialog for these books (nothing for none). */
export function editBooks(books: readonly Book[]): void {
  if (books.length) set(books);
}

/** Closes the dialog. */
export function closeEditBooks(): void {
  set(null);
}

/** The books the dialog edits; null while it is closed. */
export function useEditing(): readonly Book[] | null {
  return useSyncExternalStore(
    (tell) => {
      watchers.add(tell);
      return () => watchers.delete(tell);
    },
    () => editing,
  );
}
