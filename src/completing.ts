// What a box typed by hand completes itself with: the authors, series, cycles, tags and publishers
// the library's books carry already, so that a name is written as it was the first time. The names
// come from the index (`library_names`, `folder/find.rs`), the most books first; what is offered for
// the letters typed is found here, key by key, with no question asked. Drawn by
// `components/NameBox.tsx`.

import type { Count } from "./finding";
import { cycleOf, normalize } from "./library";
import type { Book } from "./types";

/** The names a box is about; `field:` and its identity for a field of the library's own. */
export type NameKind = "authors" | "series" | "cycles" | "tags" | "publishers" | `field:${string}`;

/** What stands between two tags: the commas of every script (Latin, Chinese and Japanese, Arabic), or a new line. */
export const COMMAS = /[,\n、，،]/;

/** How many names are offered at once. */
export const OFFERED = 8;

export interface Name extends Count {
  /** Its letters as they are compared: no capital, no accent. */
  letters: string;
  /** Its words, each after a space, without punctuation. */
  words: string;
}

/** Compared letter by letter: no capital, no accent; the spaces and the punctuation stay. */
const lettersOf = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();

export const namesOf = (counts: readonly Count[]): Name[] => counts.map((c) => ({ ...c, letters: lettersOf(c.value), words: ` ${normalize(c.value)}` }));

/** What is left of `name` after the letters typed; null when it does not begin with them. */
export function restOf(name: string, typed: string): string | null {
  const wanted = lettersOf(typed);
  if (!wanted || !lettersOf(name).startsWith(wanted)) return null;
  // (a letter and its accent may be one sign or two: the longest beginning that reads the same)
  let end = 0;
  for (let at = 1; at <= name.length && lettersOf(name.slice(0, at)).length <= wanted.length; at++) end = at;
  return lettersOf(name.slice(0, end)) === wanted ? name.slice(end) : null;
}

export interface Offer {
  names: Name[];
  /** The first name goes on from the letters typed: it is written in the box, ready to be taken. */
  ahead: boolean;
}

/**
 * The names offered for what is typed: those that begin with it, then those that have its words
 * further on ("black com" finds "The Black Company"), each in the order given (the most books first).
 * The first is the one the box goes on with. When a shorter known name stands at its beginning, that
 * one comes before it: "war" gives "Warhammer", then "warhammer " gives "Warhammer 40,000".
 * Nothing is written ahead when what is typed is a known name already, whatever its capitals: a
 * name being put right by hand is not put back.
 */
export function offered(names: readonly Name[], typed: string, taken: readonly string[] = []): Offer {
  const wanted = lettersOf(typed.trimStart());
  const words = normalize(typed).split(" ").filter(Boolean);
  if (!wanted.trim() || !words.length) return { names: [], ahead: false };
  const begins: Name[] = [];
  const holds: Name[] = [];
  let known = false;
  for (const name of names) {
    if (name.letters === wanted.trimEnd()) known = true;
    if (name.value === typed.trim() || taken.includes(name.value)) continue;
    if (name.letters.startsWith(wanted)) begins.push(name);
    else if (holds.length < OFFERED && words.every((word) => name.words.includes(` ${word}`))) holds.push(name);
  }
  const most = begins[0];
  // (a known name, and a space after it: a longer one is meant)
  const ahead = !!most && (!known || /\s$/.test(typed));
  // (the known name written with other capitals: the first of the list)
  const same = begins.findIndex((n) => n.letters === wanted);
  if (same > 0) begins.unshift(...begins.splice(same, 1));
  if (ahead) {
    const shorter = begins.filter((n) => most.letters.startsWith(n.letters) && /^[\s\p{P}]/u.test(most.letters.slice(n.letters.length))).sort((a, b) => a.letters.length - b.letters.length)[0];
    if (shorter) begins.splice(0, 0, ...begins.splice(begins.indexOf(shorter), 1));
  }
  return { names: [...begins, ...holds].slice(0, OFFERED), ahead };
}

/** The name being typed at `caret`, in a box that holds several: where it is, and the others; null when the caret is inside it, not at its end. */
export function typedAt(text: string, caret: number, separator?: RegExp): { from: number; typed: string; others: string[] } | null {
  let from = 0;
  let to = text.length;
  if (separator) {
    for (from = caret; from > 0 && !separator.test(text[from - 1]); from--);
    for (to = caret; to < text.length && !separator.test(text[to]); to++);
  }
  if (text.slice(caret, to).trim()) return null;
  while (from < caret && /\s/.test(text[from])) from++;
  const others = separator ? `${text.slice(0, from)}\n${text.slice(to)}`.split(separator).flatMap((part) => part.split("\n")) : [];
  return { from, typed: text.slice(from, caret), others: others.map((name) => name.trim()).filter(Boolean) };
}

/** The names of one kind as the index gives them, for the stand-ins; the publishers are not on a book's line. */
export function namesLocally(books: readonly Book[], kind: string): Count[] {
  const counts = new Map<string, number>();
  const valuesOf = (book: Book): string[] => {
    if (kind === "authors") return book.authors;
    if (kind === "tags") return book.tags;
    if (kind === "series") return book.series ? [book.series] : [];
    if (kind === "cycles") return [cycleOf(book)?.value ?? ""];
    const own = kind.startsWith("field:") ? book.fields?.[kind.slice("field:".length)] : undefined;
    return Array.isArray(own) ? own : typeof own === "string" ? [own] : [];
  };
  for (const book of books) for (const value of new Set(valuesOf(book))) if (value) counts.set(value, (counts.get(value) ?? 0) + 1);
  return [...counts].map(([value, n]) => ({ value, books: n })).sort((a, b) => b.books - a.books || (a.value < b.value ? -1 : 1));
}
