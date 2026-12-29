// The reader's tools, in one list: a tool is a file (or a few) of this folder and an entry here.
// The bar, the keys, the panels and the bar of a passage selected are drawn from the list
// (`Bar.tsx`, `useKeys.ts`, `Panel.tsx`, `PassageBar.tsx`): `components/BookReader.tsx` knows none
// of them by name.

import { NOTE_COLOURS } from "../notes";
import { canBeDefined, DEFINE } from "./wordAsked";
import { Footnote } from "./Footnote";
import { late } from "./late";
import type { NotesKept } from "./notesKept";
import type { Passage, Reader, ReaderPart } from "./reader";
import { Stretches } from "./Stretches";
import { SearchAsked } from "./SearchAsked";
import { ALOUD, VOICES, voicesFor } from "./voices";

/** A key held with others. On a Mac, `ctrl` is ⌘. */
export interface ToolKey {
  key: string;
  ctrl?: boolean;
  shift?: boolean;
}

/** One thing a tool does with a passage selected: a button of the small bar beside it. */
export interface PassageAction {
  name: string;
  /** A key of the translations. */
  label: string;
  /** Its look, when it is not a word: the label is then said, not written. */
  className?: string;
  /** The books it is for, and the passages (none given: whether it is for any); those of its tool when it says nothing. */
  offered?: (reader: Reader, passage?: Passage) => boolean;
  does: (reader: Reader, passage: Passage) => void;
}

export interface ReaderTool {
  /** Its name in the list, and its panel's (`Reader.panel`), and what it keeps (`Reader.kept`). */
  name: string;
  /** What it is called: a key of the translations. */
  label: string;
  /** The books it is for; every book when it says nothing. Before the book is open, `reader.fixed` is not known. */
  offered?: (reader: Reader) => boolean;
  /** It works while the book is still being opened. */
  early?: boolean;
  /** Its button's side of the bar; none, no button. */
  button?: "start" | "end";
  /** Its key. It is also written in the list Settings shows (`SHORTCUTS` in `keys.ts`). */
  key?: ToolKey;
  /**
   * Its panel, opened by its button and its key. `nav`: a list of places, for a screen reader.
   * `beside`: it stays open while one reads, with no shade over the page, and the page keeps its
   * wheel and its clicks; it takes the focus where it wants, and has its own way to be closed.
   */
  panel?: { body: ReaderPart; className: string; nav?: boolean; beside?: boolean };
  /** What its button and its key do, for a tool with no panel; and whether it is on. */
  act?: (reader: Reader) => void;
  on?: (reader: Reader) => boolean;
  /** Drawn over the page as long as the book is open: what listens to the engine, or shows by itself. */
  over?: ReaderPart;
  /** What it offers for a passage selected. */
  passage?: PassageAction[];
  /** What it says there, under what is offered: a key of the translations. */
  passageSaid?: (reader: Reader) => string | null;
}

/**
 * The notes of the book, once they are read (`notesKept.ts`); nothing when the program keeps none:
 * the tools below are then not offered.
 */
const notes = (reader: Reader) => reader.kept.notes as NotesKept | undefined;

export const TOOLS: readonly ReaderTool[] = [
  { name: "contents", label: "reading.contents", button: "start", panel: { body: late(() => import("./Contents")), className: "reading-contents", nav: true } },
  {
    name: "search",
    label: "reader.search.label",
    button: "start",
    key: { key: "F", ctrl: true },
    // (a comic has no words)
    offered: ({ format }) => format !== "CBZ" && format !== "CBR",
    panel: { body: late(() => import("./Search")), className: "reading-search", beside: true },
    over: SearchAsked,
  },
  // (a call to a note pressed in the page: nothing in the bar. Not read late: a call pressed before it is there would be followed)
  { name: "footnote", label: "reader.footnote.label", offered: ({ format }) => format !== "CBZ" && format !== "CBR", over: Footnote },
  // (nothing in the bar for these two: the time read, and the end of the book)
  { name: "stretches", label: "readingLife.time", over: Stretches },
  { name: "ended", label: "readingLife.ask", over: late(() => import("./Ended")) },
  { name: "look", label: "reading.look", button: "end", early: true, panel: { body: late(() => import("./Display")), className: "reading-look" } },
  // (the key alone: its button is in "Display")
  {
    name: "whole",
    label: "reading.display.fitPage",
    key: { key: "0", ctrl: true },
    offered: ({ fixed }) => fixed,
    act: ({ own, onOwn }) => own.fit && onOwn({ ...own, fit: undefined }),
  },
  // the book's highlights, notes and bookmarks: what reads them and draws them over the page, always
  // there; what is offered once the program is known to keep them
  { name: "notesOver", label: "reader.notes.title", over: late(() => import("./NotesOver")) },
  {
    name: "notes",
    label: "reader.notes.title",
    button: "start",
    key: { key: "N", ctrl: true, shift: true },
    offered: (reader) => !!notes(reader),
    panel: { body: late(() => import("./NotesPanel")), className: "reading-contents reading-notes" },
    passage: [
      ...NOTE_COLOURS.map((colour) => ({
        name: colour,
        label: `reader.notes.highlight.${colour}`,
        className: `reading-swatch reading-swatch-${colour}`,
        offered: (reader: Reader) => !reader.fixed,
        does: (reader: Reader, passage: Passage) => void notes(reader)?.of.highlight(passage, colour),
      })),
      { name: "write", label: "reader.notes.write", offered: (reader) => !reader.fixed, does: (reader, passage) => void notes(reader)?.of.write(passage) },
      { name: "writeHere", label: "reader.notes.writeHere", offered: (reader) => reader.fixed, does: (reader) => void notes(reader)?.of.writeHere() },
      { name: "copy", label: "connector.copy", does: (reader, passage) => void notes(reader)?.of.copy(passage) },
    ],
    passageSaid: (reader) => (reader.fixed ? "reader.notes.fixed" : null),
  },
  // (it asks nothing of the notes: it is there when the program keeps none)
  {
    name: DEFINE,
    label: "reader.define.label",
    offered: ({ format }) => format !== "CBZ" && format !== "CBR",
    over: late(() => import("./Define")),
    passage: [{ name: "define", label: "reader.define.action", offered: (_, passage) => !passage || canBeDefined(passage.text), does: ({ keep }, passage) => keep(DEFINE, passage) }],
  },
  {
    name: "bookmark",
    label: "reader.notes.bookmark",
    button: "start",
    key: { key: "B", ctrl: true },
    offered: (reader) => !!notes(reader),
    act: (reader) => void notes(reader)?.of.mark(),
    on: (reader) => !!notes(reader)?.marked,
  },
  // (the voices are asked for every book whose text there is; the button waits for one that speaks its language)
  { name: VOICES, label: "reading.aloud.name", offered: ({ fixed }) => !fixed, over: late(() => import("./AskVoices")) },
  {
    name: ALOUD,
    label: "reading.aloud.name",
    button: "end",
    key: { key: "U", ctrl: true, shift: true },
    offered: ({ fixed, book, kept }) => !fixed && voicesFor(book, kept[VOICES]).length > 0,
    act: ({ keep, kept }) => keep(ALOUD, !kept[ALOUD]),
    on: ({ kept }) => !!kept[ALOUD],
    over: late(() => import("./Aloud")),
  },
];
