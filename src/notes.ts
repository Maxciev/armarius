// A book's highlights, notes and bookmarks, as the window and the Rust side say them
// (docs/READER.md, "What is kept, and where" and "The contract between the Rust and the window").
// What the reader does with them is in `reader/notesKept.ts`; this file is small, for the pages that
// only say how many a book has.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** The colours of a highlight, in the order they are offered (drawn by `--note-<colour>`, `12-reading-notes.css`). */
export const NOTE_COLOURS = ["yellow", "green", "blue", "pink", "violet"] as const;
export type NoteColour = (typeof NOTE_COLOURS)[number];
export type NoteKind = "highlight" | "note" | "bookmark";

/** A highlight, a note or a bookmark: one kind of thing, kept in `notes.json` of the book's folder. */
export interface Note {
  id: string;
  kind: NoteKind;
  /** The format of the file its place was taken in ("EPUB"). */
  format: string;
  /** Its place in that file; null when it is known by its text and its part of the book alone. */
  cfi: string | null;
  /** The part of the book before it, 0 to 1. */
  fraction: number;
  chapter: string | null;
  /** The passage; empty for a bookmark, and for a note on a page. */
  text: string;
  /** What is written on each side of it, forty characters at most: how it is found in another file. */
  before: string;
  after: string;
  colour: NoteColour | null;
  /** What the reader wrote. */
  words: string;
  made: string;
  changed: string;
  /** The person; null is the library's first. */
  by: string | null;
  from: string;
  gone: boolean;
}

/** A note as it is given to be kept: without `id`, a new one. */
export type NoteDraft = Omit<Note, "id" | "made" | "changed" | "from" | "gone"> & { id?: string };

/** The most characters written in a note (`WORDS_MOST` of `folder/notes.rs`). */
export const WORDS_MOST = 20_000;

/** The order of the book: the Rust side answers in it, and what is made since is put in its place. */
export const inBookOrder = (notes: readonly Note[]): Note[] => [...notes].sort((a, b) => a.fraction - b.fraction || (a.made < b.made ? -1 : a.made > b.made ? 1 : 0) || (a.id < b.id ? -1 : 1));

/**
 * The book's notes; null when the program does not know them: a window newer than its program, as
 * long as the Rust side of the notes is not in it. Nothing is then offered nor said of notes. (A
 * command that is there refuses with a code; Tauri answers for one that is not, with a sentence.)
 */
export async function notesGet(id: number): Promise<Note[] | null> {
  try {
    const notes = await invoke<unknown>("notes_get", { id });
    return Array.isArray(notes) ? (notes as Note[]) : null;
  } catch (e) {
    if (e && typeof e === "object" && "code" in e) throw e;
    return null;
  }
}

/** Whether the program keeps notes: asked of a book that is not there, which it refuses when it does. */
export const notesKnown = (): Promise<boolean> =>
  notesGet(0).then(
    (notes) => notes !== null,
    () => true,
  );

/** Called with the books whose notes changed; null when they may be any. */
type NotesListener = (ids: readonly number[] | null) => void;
const listeners = new Set<NotesListener>();

/** This window changed the notes of a book: the Rust side tells only of what others change. */
export function tellNotes(id: number) {
  for (const listener of [...listeners]) listener([id]);
}

/**
 * Hears of the notes another program changed (`notes-changed`: a sync tool, a merge); when the
 * system lost track of what changed in the library, of every book's. `ours`: also of those this
 * window changes. Returns what stops it.
 */
export function onNotes(listener: NotesListener, { ours }: { ours: boolean }): () => void {
  if (ours) listeners.add(listener);
  const heard = [
    listen<number[]>("notes-changed", ({ payload }) => listener(payload)),
    listen<{ whole?: boolean } | null>("library-changed", ({ payload }) => {
      if (payload?.whole) listener(null);
    }),
  ];
  return () => {
    listeners.delete(listener);
    for (const stop of heard)
      stop.then(
        (off) => off(),
        () => {},
      );
  };
}
