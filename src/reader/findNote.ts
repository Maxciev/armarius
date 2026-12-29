// Where a note is in a book's text: what is written around a place, kept with the note, and the
// note found again by it in another file of the same book (docs/READER.md, decision 3).
//
// The engine has a search of its own (`view.search`), which is not used here: it forgets the places
// of the search before it, the reader's own perhaps, and marks what it finds on the page.
//
// Two files of one book differ by their quotes, their dashes, their spaces, their hyphens: letters
// and figures alone are compared, small and capital the same.

import type { Note } from "../notes";

/** How much is kept on each side of a note, in characters (`AROUND` of `folder/notes.rs`). */
const AROUND = 40;
/** How many letters, the passage's and those around it, must be the same for a place to be the note's. */
const ENOUGH = 16;
/** A passage at least this long, not found whole (a word put right in the new file), is looked for by its two ends. */
const LONG = 60;
const END = 16;

const RUNS = /[\p{L}\p{N}]+/gu;
/** (a Greek sigma has two small forms, by its place in the word: a passage may be cut inside one) */
const small = (text: string) => text.toLowerCase().replace(/ς/g, "σ");
/** The letters and figures of a text, in small letters, one after the other. */
export const lettersIn = (text: string): string => (text.match(RUNS) ?? []).map(small).join("");

/** The letters of a page's text, and where each is in it. */
export interface Letters {
  text: string;
  /** For each letter: its text node (its number in `nodes`), and where it begins there. */
  nodes: Text[];
  inNode: number[];
  at: number[];
}

const within = (doc: Document): Element => doc.body ?? doc.documentElement;

export function lettersOf(doc: Document): Letters {
  const nodes: Text[] = [];
  const inNode: number[] = [];
  const at: number[] = [];
  const parts: string[] = [];
  // (4: the texts; 8: those an XHTML page writes as CDATA)
  const walker = doc.createTreeWalker(within(doc), 4 | 8);
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    if (/^(script|style)$/i.test(node.parentElement?.localName ?? "")) continue;
    const n = nodes.push(node) - 1;
    for (const run of node.data.matchAll(RUNS)) {
      const word = small(run[0]);
      if (word.length === run[0].length) {
        for (let i = 0; i < word.length; i += 1) {
          inNode.push(n);
          at.push(run.index + i);
        }
        parts.push(word);
        continue;
      }
      // (a letter whose small form is written with two: "İ")
      let from = run.index;
      for (const letter of run[0]) {
        const its = small(letter);
        for (let i = 0; i < its.length; i += 1) {
          inNode.push(n);
          at.push(from);
        }
        parts.push(its);
        from += letter.length;
      }
    }
  }
  return { text: parts.join(""), nodes, inNode, at };
}

/** The passage from the letter `from` to the one before `to`; a point when they are the same. */
function rangeOf(letters: Letters, from: number, to: number): Range {
  const { nodes, inNode, at } = letters;
  const range = nodes[0].ownerDocument.createRange();
  range.setStart(nodes[inNode[from]], at[from]);
  if (to > from) {
    const node = nodes[inNode[to - 1]];
    const begins = at[to - 1];
    range.setEnd(node, begins + ((node.data.codePointAt(begins) ?? 0) > 0xffff ? 2 : 1));
  } else range.collapse(true);
  return range;
}

/** How many letters are the same, from the end of the one and of the other, or from their beginning. */
function sameEnd(a: string, b: string): number {
  let n = 0;
  while (n < a.length && n < b.length && a[a.length - 1 - n] === b[b.length - 1 - n]) n += 1;
  return n;
}
function sameStart(a: string, b: string): number {
  let n = 0;
  while (n < a.length && n < b.length && a[n] === b[n]) n += 1;
  return n;
}

function* placesOf(text: string, wanted: string): Generator<number> {
  for (let i = text.indexOf(wanted); i >= 0; i = text.indexOf(wanted, i + 1)) yield i;
}

type Around = Pick<Note, "text" | "before" | "after">;

/**
 * The note's place in a page's text: its passage, that of several that has the most of what was
 * around it; for a bookmark, the point between what was before it and what was after. Null when
 * the page does not hold it, or holds too little of it to be sure.
 */
export function findIn(letters: Letters, note: Around): Range | null {
  const [passage, before, after] = [note.text, note.before, note.after].map(lettersIn);
  const { text } = letters;
  if (!text) return null;
  const best = (places: Iterable<number>, length: number) => {
    let found: { from: number; same: number } | null = null;
    for (const from of places) {
      const same = sameEnd(text.slice(Math.max(0, from - before.length), from), before) + sameStart(text.slice(from + length, from + length + after.length), after);
      if (!found || same > found.same) found = { from, same };
    }
    return found;
  };
  if (!passage) {
    // (a bookmark: both sides, else the one that is long enough by itself)
    const tries: [string, number][] = [
      [before + after, before.length],
      [after, 0],
      [before, before.length],
    ];
    for (const [wanted, point] of tries) {
      if (wanted.length < ENOUGH) continue;
      const from = text.indexOf(wanted);
      if (from >= 0) return rangeOf(letters, Math.min(from + point, text.length - 1), Math.min(from + point, text.length - 1));
    }
    return null;
  }
  const whole = best(placesOf(text, passage), passage.length);
  if (whole) return passage.length + whole.same >= Math.min(ENOUGH, passage.length + before.length + after.length) ? rangeOf(letters, whole.from, whole.from + passage.length) : null;
  if (passage.length < LONG) return null;
  for (const from of placesOf(text, passage.slice(0, END))) {
    const last = text.indexOf(passage.slice(-END), from + END);
    const length = last + END - from;
    if (last >= 0 && Math.abs(length - passage.length) <= passage.length / 5) return rangeOf(letters, from, from + length);
  }
  return null;
}

const oneSpace = (text: string) => text.replace(/\s+/g, " ");

const BLOCK = "p, div, h1, h2, h3, h4, h5, h6, li, dt, dd, td, th, pre, blockquote, figcaption, section, article, body";
/** The text of a range as it is read: a paragraph's last word is not joined to the next one's first. */
function readOf(range: Range): string {
  const top = range.commonAncestorContainer;
  if (top.nodeType !== 1) return range.toString();
  let said = "";
  let block: Element | null | undefined;
  const walker = top.ownerDocument!.createTreeWalker(top, 4 | 8);
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    if (!range.intersectsNode(node)) continue;
    const words = node.data.slice(node === range.startContainer ? range.startOffset : 0, node === range.endContainer ? range.endOffset : undefined);
    const its = node.parentElement?.closest(BLOCK);
    if (said && its !== block) said += " ";
    said += words;
    block = its;
  }
  return said;
}

/** What is written on each side of a passage (or of a point), and how far in the page it begins, 0 to 1. */
export function around(range: Range): { before: string; after: string; part: number } {
  const doc = range.startContainer.ownerDocument!;
  const side = doc.createRange();
  side.selectNodeContents(within(doc));
  const all = readOf(side).length;
  side.setEnd(range.startContainer, range.startOffset);
  const before = readOf(side);
  side.selectNodeContents(within(doc));
  side.setStart(range.endContainer, range.endOffset);
  const after = readOf(side);
  return {
    before: [...oneSpace(before.slice(-AROUND * 10))].slice(-AROUND).join(""),
    after: [...oneSpace(after.slice(0, AROUND * 10))].slice(0, AROUND).join(""),
    part: all ? Math.min(1, before.length / all) : 0,
  };
}

/** Whether a place of the page is still the note's: its passage reads the same, or a bookmark has the same words on one of its sides. */
export function stillThere(range: Range, note: Around): boolean {
  if (lettersIn(note.text)) return lettersIn(range.toString()) === lettersIn(note.text);
  if (note.text) return range.toString().trim() === note.text.trim();
  const now = around(range);
  return (["after", "before"] as const).some((side) => lettersIn(note[side]).length > 0 && lettersIn(now[side]) === lettersIn(note[side]));
}

/** Nothing is kept of the text by which the note could be found: a page of a comic, of a PDF. */
export const wordless = (note: Around): boolean => !lettersIn(note.text + note.before + note.after);

/** How far from its part of the book a note is looked for in another file, as a part of the book. */
const NEAR = 0.05;

/**
 * The parts of the book where a note may be, the nearest first: that of its place and the ones on
 * each side, and those that begin or end within a twentieth of the book of it. `starts`: where each
 * begins, 0 to 1, and the end of the last.
 */
export function partsNear(starts: readonly number[], fraction: number): number[] {
  const count = starts.length - 1;
  if (count < 1) return [];
  const far = (n: number) => (fraction < starts[n] ? starts[n] - fraction : fraction > starts[n + 1] ? fraction - starts[n + 1] : 0);
  const all = Array.from({ length: count }, (_, n) => n).sort((a, b) => far(a) - far(b) || a - b);
  const its = all[0];
  return all.filter((n) => far(n) <= NEAR || Math.abs(n - its) <= 1);
}
