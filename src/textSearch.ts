// The text of the whole library (docs/TEXT.md): what crosses between the window and the Rust side,
// and the state of the text's index, held once for what shows it: the page "In the text", the
// Library's line "Also in the text of 12 books", Settings › My library, and "under way".
//
// The index is off until the user turns it on, and nothing is asked of the text while it is off:
// only its state is (`text_index`). A search is `useTextFind.ts`'s, read with the page.

import { useEffect, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { pieces, type Correction, type Filters } from "./finding";
import { Typed } from "./typed";
import { doing, over } from "./underWay";

/** The text's index, as `text_index` answers it and the event `text-index` tells it. */
export interface TextIndex {
  on: boolean;
  state: "off" | "making" | "ready" | "stopped";
  /** How many books have a text that can be read. */
  books: number;
  /** How many of them are in the index. */
  done: number;
  /** The index's size on the disk. */
  bytes: number;
  /** What it would weigh for this library, and how long it would take, when it is off. */
  guessBytes: number;
  guessSeconds: number;
  /** Books whose text could not be read. */
  failed: number;
}

/** What is asked of the text. `cursor`: the `next` of the answer before, for the books after it. */
export interface TextQuestion {
  query: string;
  filters: Filters;
  cursor: string | null;
}

/** A place found: a part of a book that holds the words; `match`: all of them where they follow each other, else the first. */
export interface TextPlace {
  /** The file the place was read in. */
  format: string;
  part: number;
  name: string | null;
  /** For an EPUB, the part's own address in the book. */
  href: string | null;
  /** Where the part starts, as a part of the book (0 to 1). */
  fraction: number;
  before: string;
  match: string;
  after: string;
}

export interface TextFound {
  id: number;
  /** The best places, three at most. */
  places: TextPlace[];
  /** How many more there are (`text_places` gives them). */
  more: number;
}

export interface TextAnswer {
  books: TextFound[];
  total: number;
  next: string | null;
  corrected: Correction[];
}

/** The words asked of the text: a box of its own, apart from the library's search. */
export const textWords = new Typed();

/** The letters written without spaces between the words: one of them is a word to look for. */
const ALONE = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{Script=Thai}]/u;

/**
 * True when there is a word worth looking for in every book: of three letters at least (a shorter
 * one is in them all), or of one sign where words are written without spaces. A word left out
 * ("-knight") is not one to look for.
 */
export function worthAsking(query: string): boolean {
  return pieces(query).some((piece) => !piece.negate && (ALONE.test(piece.value) || piece.value.split(/\s+/).some((word) => (word.match(/[\p{L}\p{N}]/gu)?.length ?? 0) >= 3)));
}

const WORD = /[\p{L}\p{N}\p{M}]+/gu;
const wordsIn = (text: string) => text.match(WORD)?.length ?? 0;
/** How many words of a passage are enough to find it again, and it alone. */
const A_PASSAGE = 6;

/**
 * What the reader looks for to open at a place found: what was marked, as the book writes it. When
 * the words asked do not follow each other there, only the first of them is marked ("the"): the
 * reader would find it on every page, so it is given the passage's own words, from that one on.
 */
export function toFind({ before, match, after }: TextPlace, query: string): string | undefined {
  if (!match) return undefined;
  const wanted = pieces(query).filter((piece) => !piece.negate);
  if (wordsIn(match) >= wanted.reduce((sum, piece) => sum + wordsIn(piece.value), 0)) return match;
  let left = A_PASSAGE - wordsIn(match);
  const segments = (text: string) => [...new Intl.Segmenter(undefined, { granularity: "word" }).segment(text)];
  /** So many of these words, and the signs between them. */
  const some = (from: Intl.SegmentData[]) => {
    const words = from.flatMap(({ isWordLike }, n) => (isWordLike ? [n] : [])).slice(0, Math.max(left, 0));
    left -= words.length;
    return from.slice(0, words.length ? words[words.length - 1] + 1 : 0).map(({ segment }) => segment);
  };
  const then = some(segments(after)).join("");
  return some(segments(before).reverse()).reverse().join("") + match + then;
}

/** True when the library's search asks for a field ("author:lark"), which the text of a book does not know. */
export function asksField(query: string): boolean {
  return pieces(query).some((piece) => piece.field !== null);
}

/** The index as last told; `error`: why its state could not be read. */
export interface TextState {
  index: TextIndex | null;
  error: unknown;
}

const UNKNOWN: TextState = { index: null, error: null };
let state: TextState = UNKNOWN;
/** How many times the Rust side told the index's state by itself. */
let told = 0;
/** The library whose index is held: an answer asked for another is dropped. */
let library = 0;
const watchers = new Set<() => void>();

function hold(next: TextState) {
  state = next;
  const index = next.index;
  if (index?.state === "making") doing({ kind: "text", done: index.done, total: index.books }, { run: () => pauseTextIndex(true), failed: "text.notPaused" });
  else over("text");
  for (const tell of watchers) tell();
}

/**
 * Asks something of the index and holds the state it answers. What the Rust side told while it was
 * answering is newer than an answer that only begins the work: a small library can be read, and
 * said to be, before the answer to "turn it on" is here.
 */
async function ask(command: string, args: Record<string, unknown> | undefined, begins: boolean): Promise<TextIndex> {
  const [before, mine] = [told, library];
  const index = await invoke<TextIndex>(command, args);
  if (mine === library && !(begins && told !== before)) hold({ index, error: null });
  return index;
}

/** Turns the index on (its making starts) or off (its file is removed). */
export const setTextIndex = (on: boolean) => ask("set_text_index", { on }, on);

/** Stops the making of the index for now, or takes it up again. */
export const pauseTextIndex = (paused: boolean) => ask("text_index_pause", { paused }, !paused);

/** Reads the index's state again. What went wrong is held, for the page to say: nothing else needs it. */
export function readTextIndex(): Promise<void> {
  const mine = library;
  return ask("text_index", undefined, true).then(
    () => {},
    (error: unknown) => {
      if (mine === library) hold({ index: null, error });
    },
  );
}

/** Forgets the index and the words (another library; for the tests, between two windows drawn). */
export function forgetTextIndex() {
  library += 1;
  textWords.set("");
  if (state !== UNKNOWN) hold(UNKNOWN);
}

/** Holds the state of the index of the library open (`folder`), and follows it: once, for the whole window. */
export function useTextBridge(folder: string | null) {
  useEffect(() => {
    if (folder === null) return;
    void readTextIndex();
    const listening = listen<TextIndex>("text-index", ({ payload }) => {
      told += 1;
      hold({ index: payload, error: null });
    });
    return () => {
      void listening.then((stop) => stop());
      forgetTextIndex();
    };
  }, [folder]);
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** The index's state, drawn again each time it changes. */
export function useTextState(): TextState {
  return useSyncExternalStore(watch, () => state);
}
