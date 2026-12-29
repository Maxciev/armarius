// Stands in for the Rust side of the notes (`folder/notes.rs`, the contract of docs/READER.md),
// for the window opened in a browser (`devMock.ts`) and for the tests (`testing/backend.ts`).
//
// `on` is false as long as the program does not know the commands: they are then refused as Tauri
// refuses one that is not there, with a sentence. `?notes` in the address of the window in a
// browser, or `backend.notes.on = true` in a test, stands for the program that has them.

import { inBookOrder, type Note, type NoteDraft } from "./notes";

const COMMANDS = ["notes_get", "note_put", "note_remove", "note_restore"];
const MOST = { text: 2_000, words: 20_000, cfi: 4_000 };

export class NotesStandIn {
  on = false;
  /** The notes of each book, those removed included. */
  readonly of = new Map<number, Note[]>();
  /** A book whose `notes.json` cannot be read, or not written: the fault answered. */
  readonly faults = new Map<number, string>();
  private made = 0;

  answers(command: string): boolean {
    return COMMANDS.includes(command);
  }

  /** What a book's page says of its notes: nothing at all while the program does not know them. */
  details(book: number): { notes?: number } {
    return this.on ? { notes: this.faults.has(book) ? 0 : this.kept(book).length } : {};
  }

  /** Puts a note in a book's file, as another program would. */
  add(book: number, note: Partial<Note>): Note {
    const n = ++this.made;
    const at = new Date(Date.UTC(2026, 0, 1, 12, 0, n)).toISOString();
    const whole: Note = {
      ...{ id: `note-${n}`, kind: "highlight", format: "EPUB", cfi: null, fraction: 0, chapter: null, text: "", before: "", after: "", colour: null, words: "" },
      ...{ made: at, changed: at, by: null, from: "armarius", gone: false },
      ...note,
    };
    this.of.set(book, [...(this.of.get(book) ?? []), whole]);
    return whole;
  }

  private kept(book: number): Note[] {
    return inBookOrder((this.of.get(book) ?? []).filter((note) => !note.gone));
  }

  answer(command: string, args: Record<string, unknown> = {}, library: readonly { id: number }[]): Note[] | Note | null {
    if (!this.on) throw `Command ${command} not found`;
    const book = Number(args.id);
    if (!library.some(({ id }) => id === book)) throw { code: "bookNotInLibrary", detail: String(args.id) };
    const fault = this.faults.get(book);
    if (fault) throw { code: fault, detail: "notes.json" };
    if (command === "notes_get") return structuredClone(this.kept(book));
    if (command === "note_put") return this.put(book, args.note as NoteDraft);
    const note = this.of.get(book)?.find(({ id }) => id === args.note);
    if (!note) throw { code: "noteNotFound", detail: String(args.note) };
    note.gone = command === "note_remove";
    return note.gone ? null : structuredClone(note);
  }

  private put(book: number, draft: NoteDraft): Note {
    for (const [name, most] of Object.entries(MOST)) if ([...(draft[name as keyof typeof MOST] ?? "")].length > most) throw { code: "noteTooLong", detail: String(most) };
    const there = this.of.get(book)?.find(({ id }) => id === draft.id);
    if (!there) return structuredClone(this.add(book, draft));
    Object.assign(there, draft, { gone: false, changed: new Date(Date.UTC(2026, 0, 2, 12, 0, ++this.made)).toISOString() });
    return structuredClone(there);
  }
}
