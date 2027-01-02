// Development and tests only: a stand-in for the text's index of the Rust side (docs/TEXT.md, "The
// contract between the Rust and the window"), for `devMock.ts` and `testing/backend.ts`. Each book
// is given a text made up here, the same at every run: chapters with a name (none in a PDF, whose
// parts are its pages gathered), each of a few sentences. What it answers has the shape the
// contract gives; how the books are ranked is this stand-in's own.

import { findLocally, pieces } from "./finding";
import { normalize } from "./library";
import type { TextAnswer, TextFound, TextIndex, TextPlace, TextQuestion } from "./textSearch";
import type { Book } from "./types";

/** How many books an answer holds, how many places each shows, and how many `text_places` gives. */
const [PAGE, SHOWN, EVERY] = [25, 3, 50];

/** The formats whose text is read: a comic has none. */
const WITH_TEXT = ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "DOCX", "ODT", "RTF", "TXT", "PDF"];

const CHAPTERS = [
  "The Harbour at Night",
  "What the Keeper Said",
  "A Letter from the North",
  "Low Water",
  "The Second Bridge",
  "Salt and Rope",
  "The House with Nine Windows",
  "Before the Frost",
  "An Honest Ledger",
  "The Long Way Home",
];

const SENTENCES = [
  "The lantern swung once over the black water and went out.",
  "Nobody in the village would say who had rung the bell.",
  "She counted the steps down to the quay, and there was one too many.",
  "He had kept the letter folded in his coat since the winter, and never opened it.",
  "Rain came in from the estuary and the whole street smelled of rope and tar.",
  "“You were told to wait,” said the old woman, and she closed the shutters.",
  "They crossed the second bridge before dawn, with the mule and what was left of the bread.",
  "On the table lay a map of a country that none of them had heard of.",
  "The white tower stood where the road ended, and no birds would land on it.",
  "Every spring the river took back a little of the garden.",
  "It was the clerk who noticed that the ledger had been written twice, in the same hand.",
  "A small ship waited beyond the reef with no light at its mast.",
  "The dragon on the inn’s sign had lost its paint, and most of its teeth.",
  "“There is a door behind the clock,” he said, “and I have never found the key.”",
  "The snow had covered the tracks, but not the smell of the smoke.",
  "In the morning the café was full, and everyone spoke at once of the fire.",
];

interface Part {
  name: string | null;
  sentences: string[];
}

/** The same number for the same two, spread over a whole range. */
const drawn = (a: number, b: number) => Math.abs(Math.imul(a * 73 + 11, 2654435761) ^ Math.imul(b * 151 + 7, 1597334677));

/** The made-up text of a book, by its parts; none for a book that has no text to read. */
function textOf(book: Book): Part[] {
  if (!formatOf(book)) return [];
  const seed = Math.abs(book.id);
  return Array.from({ length: 4 + (seed % 9) }, (_, part) => ({
    name: formatOf(book) === "PDF" ? null : `${part + 1}. ${CHAPTERS[drawn(seed, part) % CHAPTERS.length]}`,
    sentences: Array.from({ length: 4 }, (_, n) => SENTENCES[drawn(seed + part * 13, n + 1) % SENTENCES.length]),
  }));
}

const formatOf = (book: Book) => book.formats.map((f) => f.toUpperCase()).find((f) => WITH_TEXT.includes(f));

/** What is looked for: words (the last letters of one may be missing), or words kept together. */
interface Wanted {
  words: string[];
  negate: boolean;
}

const wantedOf = (query: string): Wanted[] =>
  pieces(query).flatMap(({ value, negate, together }): Wanted[] => {
    const words = normalize(value).split(" ").filter(Boolean);
    return together ? [{ words, negate }] : words.map((word) => ({ words: [word], negate }));
  });

/** Where words are in a sentence, as they are written there: from the first letter of the first to the last of the last. */
function foundIn(sentence: string, { words }: Wanted): [number, number] | null {
  const held = [...sentence.matchAll(/[\p{L}\p{N}]+/gu)].map((m) => ({ word: normalize(m[0]), from: m.index, to: m.index + m[0].length }));
  // (a word of three letters is the beginning of others; a phrase's words are whole)
  const same = (word: string, wanted: string) => word === wanted || (words.length === 1 && wanted.length >= 3 && word.startsWith(wanted));
  const at = held.findIndex((_, n) => words.length > 0 && words.every((wanted, i) => held[n + i] !== undefined && same(held[n + i].word, wanted)));
  return at < 0 ? null : [held[at].from, held[at + words.length - 1].to];
}

/** Every place of a book that holds all that is wanted, and nothing that is left out. */
function placesIn(book: Book, wanted: Wanted[]): TextPlace[] {
  const parts = textOf(book);
  const [out, kept] = [wanted.filter((w) => w.negate), wanted.filter((w) => !w.negate)];
  if (!kept.length) return [];
  return parts.flatMap((part, n): TextPlace[] => {
    const holds = (w: Wanted) => part.sentences.some((sentence) => foundIn(sentence, w));
    if (!kept.every(holds) || out.some(holds)) return [];
    // (the words that follow each other are one place, marked whole; else the first of them is)
    const all: Wanted = { words: kept.flatMap((w) => w.words), negate: false };
    const marked = part.sentences.some((sentence) => foundIn(sentence, all)) ? all : kept[0];
    const at = part.sentences.findIndex((sentence) => foundIn(sentence, marked));
    const [from, to] = foundIn(part.sentences[at], marked)!;
    const sentence = part.sentences[at];
    return [
      {
        format: formatOf(book)!,
        part: n,
        name: part.name,
        href: formatOf(book) === "EPUB" ? `text/part${n + 1}.xhtml` : null,
        fraction: n / parts.length,
        before: `${at ? `${part.sentences[at - 1]} ` : ""}${sentence.slice(0, from)}`,
        match: sentence.slice(from, to),
        after: `${sentence.slice(to)}${part.sentences[at + 1] ? ` ${part.sentences[at + 1]}` : ""}`,
      },
    ];
  });
}

/** What a hundred thousand words take, for the guesses: figures of the stand-in, measured nowhere. */
const [BYTES_A_BOOK, SECONDS_A_BOOK] = [240_000, 0.055];

export class TextStandIn {
  on = false;
  paused = false;
  /** How many books are in the index. */
  done = 0;
  failed = 0;

  /** `tell`: the event `text-index`. */
  constructor(private readonly tell: (index: TextIndex) => void) {}

  /** The index's state, for these books. */
  state(library: readonly Book[]): TextIndex {
    const books = library.filter(formatOf).length;
    const done = this.on ? Math.min(this.done, books) : 0;
    return {
      on: this.on,
      state: !this.on ? "off" : done >= books ? "ready" : this.paused ? "stopped" : "making",
      books,
      done,
      bytes: done * BYTES_A_BOOK,
      guessBytes: books * BYTES_A_BOOK,
      guessSeconds: books * SECONDS_A_BOOK,
      failed: this.on ? this.failed : 0,
    };
  }

  /** So many books more are read, and the window is told. */
  read(library: readonly Book[], more: number): TextIndex {
    if (this.on && !this.paused) this.done += more;
    const now = this.state(library);
    this.tell(now);
    return now;
  }

  answers(command: string): boolean {
    return ["text_index", "set_text_index", "text_index_pause", "text_find", "text_places"].includes(command);
  }

  answer(command: string, args: Record<string, unknown> | undefined, library: readonly Book[]): TextIndex | TextAnswer | TextPlace[] {
    switch (command) {
      case "set_text_index":
        this.on = !!args?.on;
        this.paused = false;
        this.done = 0;
        return this.state(library);
      case "text_index_pause":
        this.paused = !!args?.paused;
        return this.state(library);
      case "text_find":
        return this.find(library, args?.question as TextQuestion);
      case "text_places": {
        this.mustBeOn();
        const book = library.find((b) => b.id === Number(args?.id));
        return book ? placesIn(book, wantedOf(String(args?.query))).slice(0, EVERY) : [];
      }
      default:
        return this.state(library);
    }
  }

  private mustBeOn() {
    if (!this.on) throw { code: "textOff", detail: "" };
  }

  private find(library: readonly Book[], { query, filters, cursor }: TextQuestion): TextAnswer {
    this.mustBeOn();
    const wanted = wantedOf(query);
    // (an index being made answers with the books it has)
    const read = library.filter(formatOf).slice(0, this.done);
    const kept = new Set(findLocally([...library], "", filters));
    const found = read
      .filter((book) => kept.has(book.id))
      .map((book) => ({ id: book.id, places: placesIn(book, wanted) }))
      .filter(({ places }) => places.length)
      .sort((a, b) => b.places.length - a.places.length || a.id - b.id);
    const from = Number(cursor ?? 0);
    const books = found.slice(from, from + PAGE).map(({ id, places }): TextFound => ({ id, places: places.slice(0, SHOWN), more: Math.max(0, places.length - SHOWN) }));
    return { books, total: found.length, next: from + PAGE < found.length ? String(from + PAGE) : null, corrected: [] };
  }
}
