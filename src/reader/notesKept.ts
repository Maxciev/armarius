// The notes of the book open: what the Rust side keeps of them, where each is in this file, and
// what is done with them. One object for as long as the book is open (`NotesOver.tsx` makes it); what
// it shows is kept in the reader (`reader.kept.notes`), where the button, the panel, the passage's bar
// and what is drawn over the page read it.
//
// - A change is written, then shown: what the page shows is what is kept. Changes go one after the
//   other, so that the words of a new note find the note that the first of them made.
// - A note's place is checked against its text before anything is drawn or gone to: a file put in
//   the place of another has the same name, and its places are not the same.

import { invoke } from "@tauri-apps/api/core";
import i18n from "i18next";
import { inOrder } from "../inOrder";
import { putAway, say, sayFailed } from "../messages";
import { inBookOrder, notesGet, onNotes, tellNotes, type Note, type NoteColour, type NoteDraft, type NoteKind } from "../notes";
import { dropUnsafe } from "../bookGuard.js";
import type { View, ViewEvents } from "../vendor/foliate-js/view.js";
import { drawNote } from "./drawNote";
import { around, findIn, lettersIn, lettersOf, partsNear, stillThere, wordless, type Letters } from "./findNote";
import type { Passage, Reader } from "./reader";
import { boxOf } from "./usePassage";

/** Where a note is in this file. */
export interface NotePlace {
  /** The part of the book, and the place in it. */
  index: number;
  cfi: string;
}

/** The note being read or written in its box. */
export interface Opened {
  /** Another for each opening. */
  key: number;
  /** As it was opened; without `id`, not kept yet. */
  note: NoteDraft;
  /** Where its passage shows, beside which the box is put. */
  box: Passage["box"] | null;
}

export interface NotesKept {
  /** In the order of the book. */
  list: readonly Note[];
  /** Where each is in this file: null when it is not found in it; none while it is looked for. */
  places: ReadonlyMap<string, NotePlace | null>;
  opened: Opened | null;
  /** A bookmark is on the page shown. */
  marked: boolean;
  /** The notes written on the page shown, not on a passage of it. */
  here: readonly Note[];
  /** Why the notes could not be read. */
  failed: unknown;
  of: BookNotes;
}

/** The notes of the book open; none as long as they are not read, or when the program does not know them. */
export const notesOf = (reader: Reader): NotesKept | undefined => reader.kept.notes as NotesKept | undefined;

/** What a note becomes with words, or without: one on a passage is a highlight, or a note. */
const kindOf = ({ kind, text, words }: NoteDraft): NoteKind => (kind === "bookmark" ? kind : text ? (words ? "note" : "highlight") : "note");

/** What the Rust side is given of a note: not what is its own to say. */
const drafted = (note: NoteDraft): NoteDraft => {
  const { id, format, cfi, fraction, chapter, text, before, after, colour, words, by } = note;
  return { ...(id ? { id } : {}), kind: kindOf(note), format, cfi, fraction, chapter, text, before, after, colour, words, by };
};

/** How many parts of the book read to look for notes are kept in memory, the last read. */
const PARTS_KEPT = 12;

interface Part {
  doc: Document;
  letters?: Letters;
}

export class BookNotes {
  /** The reader as last drawn, and what its page is drawn in. */
  private reader: Reader;
  private stage: HTMLElement | null = null;
  private view: View;
  private line = inOrder();
  private stopped = true;
  private known = false;
  private list: Note[] = [];
  private places = new Map<string, NotePlace | null>();
  private failed: unknown = null;
  private marked = false;
  private here: Note[] = [];
  private opened: Opened | null = null;
  /** The box's note as it is now, the words last typed in it included; what was last kept of it. */
  private writing: { key: number; note: NoteDraft; kept: string; page?: string } | null = null;
  private openings = 0;
  /** What is drawn over the page shown: the place, and how. */
  private drawn = new Map<string, { note: Note; how: string }>();
  private parts = new Map<number, Promise<Part | null>>();
  private looking = 0;

  constructor(reader: Reader, view: View) {
    this.reader = reader;
    this.view = view;
  }

  /** The reader was drawn again. */
  follow(reader: Reader, stage: HTMLElement | null) {
    this.reader = reader;
    this.stage = stage;
  }

  /** Reads the notes and listens to the engine; returns what ends it. */
  start(): () => void {
    const { view } = this;
    this.stopped = false;
    const overlay = () => {
      // (another page is laid out: nothing is drawn on it yet)
      this.drawn.clear();
      // (the engine says so just before it holds the page)
      void Promise.resolve().then(() => {
        if (this.stopped) return;
        this.checkShown();
        this.draw();
      });
    };
    const load = ({ detail }: { detail: { doc: Document } }) => this.hear(detail.doc);
    const turned = () => this.look();
    const shown = ({ detail }: { detail: { value: string; range: Range } }) => this.pressed(detail.value, detail.range);
    view.addEventListener("load", load);
    view.addEventListener("create-overlay", overlay);
    view.addEventListener("relocate", turned);
    const drawing = ({ detail: { draw, annotation, range } }: ViewEvents["draw-annotation"]) => {
      // (others draw over the page too)
      if (annotation.note) draw(drawNote(annotation.note as Note, range));
    };
    view.addEventListener("show-annotation", shown);
    view.addEventListener("draw-annotation", drawing);
    // (the book is open before its tools listen: its first page is there already)
    for (const { doc } of view.renderer.getContents()) if (doc) this.hear(doc);
    const deaf = onNotes((ids) => (!ids || ids.includes(this.reader.book.id)) && void this.read(), { ours: false });
    void this.read();
    return () => {
      this.stopped = true;
      this.looking += 1;
      view.removeEventListener("load", load);
      view.removeEventListener("create-overlay", overlay);
      view.removeEventListener("relocate", turned);
      view.removeEventListener("show-annotation", shown);
      view.removeEventListener("draw-annotation", drawing);
      deaf();
      // (the words being typed when the book is closed)
      void this.keep();
    };
  }

  // ---------------------------------------------------------------- What is kept

  private tell() {
    if (this.stopped) return;
    if (!this.known) {
      if (this.reader.kept.notes) this.reader.keep("notes", undefined);
      return;
    }
    const { list, places, opened, marked, here, failed } = this;
    const kept: NotesKept = { list, places: new Map(places), opened, marked, here, failed, of: this };
    this.reader.keep("notes", kept);
  }

  /** Reads the notes again. */
  read(): Promise<void> {
    return this.line(async () => {
      try {
        const notes = await notesGet(this.reader.book.id);
        this.known = notes !== null;
        this.failed = null;
        this.set(notes ?? []);
      } catch (e) {
        // (what was read before stays shown: nothing says it is no longer so)
        this.known = true;
        this.failed = e;
        this.tell();
      }
    });
  }

  private set(notes: readonly Note[]) {
    const before = new Map(this.list.map((note) => [note.id, note]));
    this.list = inBookOrder(notes);
    const same = (a: Note, b: Note | undefined) => !!b && a.cfi === b.cfi && a.format === b.format && a.text === b.text && a.before === b.before && a.after === b.after;
    this.places = new Map(this.list.flatMap((note) => (this.places.has(note.id) && same(note, before.get(note.id)) ? [[note.id, this.places.get(note.id)!]] : [])));
    this.checkShown();
    this.show();
    void this.lookFor();
  }

  /** What changed is drawn on the page, and told. */
  private show() {
    this.draw();
    this.onPage();
    this.tell();
  }

  /** Asks the Rust side to change a note, and shows it as it is then; false when it could not. */
  private async change(cmd: "note_put" | "note_restore", args: Record<string, unknown>, failed: string): Promise<Note | null> {
    const { book } = this.reader;
    try {
      const note = await invoke<Note>(cmd, { id: book.id, ...args });
      this.set([...this.list.filter(({ id }) => id !== note.id), note]);
      tellNotes(book.id);
      return note;
    } catch (e) {
      sayFailed(i18n.t(failed), e, { about: book.title });
      return null;
    }
  }

  private put(note: NoteDraft): Promise<Note | null> {
    return this.change("note_put", { note: drafted(note) }, "reader.notes.notSaved");
  }

  /** Takes a note away; said with "Undo". */
  remove(note: Note): Promise<void> {
    if (this.writing?.note.id === note.id) {
      this.writing = null;
      this.opened = null;
    }
    return this.line(async () => {
      const { book } = this.reader;
      try {
        await invoke("note_remove", { id: book.id, note: note.id });
      } catch (e) {
        sayFailed(i18n.t("reader.notes.notRemoved"), e, { about: book.title });
        // (as it is kept now: another computer may have removed it)
        void this.read();
        return;
      }
      this.set(this.list.filter(({ id }) => id !== note.id));
      tellNotes(book.id);
      say(i18n.t(`reader.notes.removed.${note.kind}`), { about: book.title, next: { label: i18n.t("gesture.undo"), run: () => void this.restore(note.id) } });
    });
  }

  restore(note: string): Promise<void> {
    return this.line(async () => {
      if (await this.change("note_restore", { note }, "reader.notes.notRestored")) putAway();
    });
  }

  // ---------------------------------------------------------------- Made from the page

  /** A note of this file, at a passage (or a point) of one of its pages; at the page itself without one. */
  private draft(kind: NoteKind, index: number, range?: Range): NoteDraft {
    const { reader, view } = this;
    const { before, after, part } = range ? around(range) : { before: "", after: "", part: 0 };
    const starts = view.getSectionFractions();
    const [from, to] = [starts[index], starts[index + 1]];
    const chapter = view.getProgressOf(index, range).tocItem?.label?.trim() || reader.at.label;
    return {
      kind,
      format: reader.format ?? "",
      cfi: view.getCFI(index, range),
      fraction: Math.min(1, Math.max(0, from === undefined || to === undefined ? reader.at.fraction : from + (to - from) * part)),
      chapter: chapter || null,
      text: "",
      before,
      after,
      colour: null,
      words: "",
      by: null,
    };
  }

  private ofPassage({ text, range, index }: Passage, colour: NoteColour | null): NoteDraft {
    // (as it is selected, its paragraphs apart; as it is written when the two differ: a line of
    // capitals is so by its style, and what the page hides is in the passage all the same)
    const written = lettersIn(text) === lettersIn(range.toString()) ? text : range.toString().replace(/\s+/g, " ").trim();
    return { ...this.draft("highlight", index, range), text: written.replace(/\u00ad/g, ""), colour };
  }

  /** The note already on that very passage. */
  private already(note: NoteDraft): Note | undefined {
    return this.list.find(({ id, text, kind }) => kind !== "bookmark" && !!text && this.places.get(id)?.cfi === note.cfi);
  }

  /** Colours a passage; one coloured already takes this colour. */
  highlight(passage: Passage, colour: NoteColour): Promise<void> {
    const made = this.ofPassage(passage, colour);
    this.view.deselect();
    return this.line(async () => {
      const there = this.already(made);
      if (there?.colour !== colour) await this.put(there ? { ...there, colour } : made);
    });
  }

  /** Opens the box of a note to write on a passage; kept once something is written in it. */
  write(passage: Passage): Promise<void> {
    const made = this.ofPassage(passage, null);
    this.view.deselect();
    return this.open(this.already(made) ?? made, passage.box);
  }

  /** Puts the words of a passage in the clipboard. */
  copy({ text }: Passage): Promise<void> {
    return navigator.clipboard.writeText(text).then(
      () => say(i18n.t("connector.copied"), { about: this.reader.book.title }),
      (e) => sayFailed(i18n.t("said.notCopied"), e, { about: this.reader.book.title }),
    );
  }

  /** The page shown: its part of the book, and where it begins when it flows. */
  private page(): { index: number; range?: Range } {
    const { renderer, lastLocation, isFixedLayout } = this.view;
    const index = lastLocation?.section?.current ?? renderer.getContents()[0]?.index ?? 0;
    const shown = isFixedLayout ? null : lastLocation?.range;
    if (!shown) return { index };
    const range = shown.cloneRange();
    range.collapse(true);
    return { index, range };
  }

  /** Opens the box of a note to write on the page shown. */
  writeHere(): Promise<void> {
    const { index, range } = this.page();
    return this.open(this.draft("note", index, range), null);
  }

  /** Sets a bookmark on the page shown, or takes away the one it has. */
  mark(): Promise<void> {
    return this.line(async () => {
      const there = this.list.filter((note) => note.kind === "bookmark" && this.isHere(note));
      if (!there.length) {
        const { index, range } = this.page();
        await this.put(this.draft("bookmark", index, range));
      } else for (const { id } of there) await this.unmark(id);
    });
  }

  private async unmark(note: string) {
    const { book } = this.reader;
    try {
      await invoke("note_remove", { id: book.id, note });
      this.set(this.list.filter(({ id }) => id !== note));
      tellNotes(book.id);
    } catch (e) {
      sayFailed(i18n.t("reader.notes.notRemoved"), e, { about: book.title });
    }
  }

  // ---------------------------------------------------------------- The box

  async open(note: NoteDraft, box: Passage["box"] | null): Promise<void> {
    // (words that could not be kept stay in their box: another does not take its place)
    if (!(await this.close()) || this.stopped) return;
    const key = ++this.openings;
    this.opened = { key, note, box };
    this.writing = { key, note, kept: JSON.stringify(drafted(note)), page: this.view.lastLocation?.cfi };
    this.tell();
  }

  /** What is typed or chosen in the box; kept when `keep` is called. */
  type(key: number, change: Partial<Pick<NoteDraft, "words" | "colour">>) {
    if (this.writing?.key === key) this.writing.note = { ...this.writing.note, ...change };
  }

  /** Keeps what the box holds, if it changed; false when it could not be kept. */
  keep(): Promise<boolean> {
    const { writing } = this;
    if (!writing) return Promise.resolve(true);
    return this.line(async () => {
      const note = { ...writing.note, words: writing.note.words.trim() };
      if (JSON.stringify(drafted(note)) === writing.kept) return true;
      // nothing written yet, nor a colour chosen; and a note on a page with no word left is taken
      // away when its box closes
      if (!note.words && !(note.text && (note.id || note.colour))) return true;
      if (!note.id && note.text) note.colour ??= "yellow";
      const kept = await this.put(note);
      if (!kept) return false;
      writing.note = { ...writing.note, id: kept.id, colour: writing.note.colour ?? note.colour };
      writing.kept = JSON.stringify(drafted({ ...note, id: kept.id }));
      return true;
    });
  }

  /** Keeps what the box holds and closes it; false, and it stays, when that could not be kept. */
  async close(): Promise<boolean> {
    const { writing } = this;
    if (!writing) return true;
    if (!(await this.keep())) return false;
    if (this.writing !== writing) return !this.writing;
    this.writing = null;
    this.opened = null;
    const emptied = !writing.note.words.trim() && !writing.note.text && writing.note.id;
    const note = emptied ? this.list.find(({ id }) => id === writing.note.id) : undefined;
    if (note) await this.remove(note);
    else this.tell();
    return true;
  }

  /** The note as the box has it, for "Remove": none when it is not kept yet. */
  kept(key: number): Note | undefined {
    const id = this.writing?.key === key ? this.writing.note.id : undefined;
    return id ? this.list.find((note) => note.id === id) : undefined;
  }

  /** Goes to a note and opens its box beside it. */
  async edit(note: Note): Promise<void> {
    await this.goTo(note);
    const place = this.places.get(note.id);
    const range = place && note.text ? this.rangeShown(place) : null;
    const doc = range?.startContainer.ownerDocument;
    await this.open(this.list.find(({ id }) => id === note.id) ?? note, range && doc && this.stage ? boxOf(range, doc, this.stage, this.view) : null);
  }

  // ---------------------------------------------------------------- Where they are

  /** Goes to a note: to its place, or to its part of the book when this file does not hold it. */
  async goTo(note: Note): Promise<void> {
    const place = this.places.has(note.id) ? this.places.get(note.id) : await this.whereIs(note);
    await this.reader.goTo(place ? place.cfi : { fraction: note.fraction });
  }

  /** The page laid out that is this part of the book. */
  private laidOut(index: number): Document | undefined {
    return this.view.isFixedLayout ? undefined : this.view.renderer.getContents().find((page) => page.index === index)?.doc;
  }

  private part(index: number): Promise<Part | null> {
    const doc = this.laidOut(index);
    if (doc) return Promise.resolve({ doc });
    let part = this.parts.get(index);
    if (!part) {
      part = (async () => {
        const read = await this.view.book.sections[index]?.createDocument?.();
        if (!read) return null;
        dropUnsafe(read);
        return { doc: read };
      })().catch(() => null);
      this.parts.set(index, part);
      for (const old of [...this.parts.keys()].slice(0, -PARTS_KEPT)) this.parts.delete(old);
    }
    return part;
  }

  /** Where the note's own place leads in this file: nothing for a place that is none, or another format's. */
  private own(note: Note): { index: number; cfi: string; anchor?: (doc: Document) => Range | Element | number } | null {
    if (!note.cfi || note.format.toUpperCase() !== (this.reader.format ?? "").toUpperCase()) return null;
    try {
      const { index, anchor } = this.view.resolveCFI(note.cfi);
      return index >= 0 ? { index, cfi: note.cfi, anchor } : null;
    } catch {
      return null;
    }
  }

  private static rangeIn(doc: Document, anchor?: (doc: Document) => Range | Element | number): Range | null {
    try {
      const at = anchor?.(doc);
      if (!at || typeof at === "number") return null;
      if ("startContainer" in at) return at;
      const range = doc.createRange();
      range.selectNode(at);
      return range;
    } catch {
      return null;
    }
  }

  /** Whether the note's own place in that page still has its text. */
  private holds(doc: Document, note: Note, anchor?: (doc: Document) => Range | Element | number): boolean {
    const range = BookNotes.rangeIn(doc, anchor);
    return !!range && (wordless(note) || stillThere(range, note));
  }

  /** The notes whose own place is in the page shown, taken there at once. */
  private checkShown() {
    for (const note of this.list) {
      if (this.places.has(note.id)) continue;
      const own = this.own(note);
      const doc = own && this.laidOut(own.index);
      if (doc && this.holds(doc, note, own.anchor)) this.places.set(note.id, { index: own.index, cfi: own.cfi });
    }
  }

  private async whereIs(note: Note): Promise<NotePlace | null> {
    const own = this.own(note);
    if (own) {
      if (wordless(note)) return { index: own.index, cfi: own.cfi };
      const part = await this.part(own.index);
      // (a page whose text cannot be read, a PDF's: its place is all there is)
      if (!part || this.holds(part.doc, note, own.anchor)) return { index: own.index, cfi: own.cfi };
    }
    if (wordless(note)) return null;
    for (const index of partsNear(this.view.getSectionFractions(), note.fraction)) {
      const part = await this.part(index);
      if (this.stopped) return null;
      const range = part && findIn((part.letters ??= lettersOf(part.doc)), note);
      if (range) return { index, cfi: this.view.getCFI(index, range) };
    }
    return null;
  }

  /** Looks for the notes whose place is not known yet, one after the other. */
  private async lookFor(): Promise<void> {
    const mine = ++this.looking;
    let found = false;
    for (const note of this.list) {
      if (this.places.has(note.id)) continue;
      const place = await this.whereIs(note).catch(() => null);
      if (mine !== this.looking || this.stopped) return;
      this.places.set(note.id, place);
      found = true;
    }
    this.parts.clear();
    if (found) this.show();
  }

  private rangeShown(place: NotePlace): Range | null {
    const doc = this.laidOut(place.index);
    if (!doc) return null;
    try {
      return BookNotes.rangeIn(doc, this.view.resolveCFI(place.cfi).anchor);
    } catch {
      return null;
    }
  }

  /** The note is on the page shown. */
  private isHere(note: Note): boolean {
    const place = this.places.get(note.id);
    const at = this.view.lastLocation;
    if (!place || !at) return false;
    const { renderer, book } = this.view;
    if (this.view.isFixedLayout) {
      const current = at.section?.current;
      if (current === undefined) return place.cfi === at.cfi;
      const spread = (index: number) => (book.sections[index] ? renderer.getSpreadOf?.(book.sections[index])?.index : undefined);
      return place.index === current || (spread(current) !== undefined && spread(place.index) === spread(current));
    }
    if (!at.range) return place.cfi === at.cfi;
    const range = this.rangeShown(place);
    if (!range || range.startContainer.ownerDocument !== at.range.startContainer.ownerDocument) return false;
    // from the page's first letter to the one before the next page's first; a page that begins with a
    // picture is known by its place, which is written from its parent and said from itself
    const inPage = at.range.compareBoundaryPoints(Range.START_TO_START, range) <= 0 && at.range.compareBoundaryPoints(Range.START_TO_END, range) > 0;
    const { index, range: start } = this.page();
    return inPage || place.cfi === this.view.getCFI(index, start);
  }

  /** Finds what is on the page shown; true when it is not what was. */
  private onPage(): boolean {
    const here = this.list.filter((note) => note.kind !== "highlight" && !note.text && this.isHere(note));
    const marked = here.some(({ kind }) => kind === "bookmark");
    const written = here.filter(({ kind }) => kind === "note");
    const same = marked === this.marked && written.length === this.here.length && written.every((note, n) => note === this.here[n]);
    this.marked = marked;
    this.here = written;
    return !same;
  }

  /** Another page is shown. */
  private look() {
    // the box was beside a passage that is no longer there (the engine also says again where it is)
    if (this.writing && this.writing.page !== this.view.lastLocation?.cfi) void this.close();
    if (this.onPage()) this.tell();
  }

  // ---------------------------------------------------------------- Drawn over the page

  /** Draws the notes of the page shown, those that changed alone. */
  private draw() {
    if (this.view.isFixedLayout) return;
    const wanted = new Map<string, { note: Note; how: string }>();
    for (const note of this.list) {
      const place = note.text ? this.places.get(note.id) : null;
      if (place && this.laidOut(place.index)) wanted.set(place.cfi, { note, how: `${note.colour} ${note.words ? "written" : ""}` });
    }
    const quiet = () => {
      // (a place that cannot be drawn leaves its note in the list)
    };
    for (const value of this.drawn.keys()) if (!wanted.has(value)) this.view.deleteAnnotation({ value }).catch(quiet);
    for (const [value, { note, how }] of wanted) if (this.drawn.get(value)?.how !== how) this.view.addAnnotation({ value, note }).catch(quiet);
    this.drawn = wanted;
  }

  /** The press being made is on a link of the book. */
  private onLink = false;

  /** What is done in a page of the book. */
  private hear(doc: Document) {
    // a click on a highlight is for it, but on a link in it (a call to a note of the book): the page is not turned, though it be near its edge
    const click = (e: MouseEvent) => {
      this.onLink = !!(e.target as Element | null)?.closest?.("a[href]");
      if (this.stopped || this.onLink) return;
      const [value] =
        this.view.renderer
          .getContents()
          .find((page) => page.doc === doc)
          ?.overlayer?.hitTest(e) ?? [];
      if (value && this.drawn.has(value)) e.preventDefault();
    };
    doc.addEventListener("click", click, true);
    // a press beside the box closes it
    doc.addEventListener("pointerdown", () => !this.stopped && this.opened && void this.close());
  }

  /** A highlight was pressed: its box opens beside it. */
  private pressed(value: string, range: Range) {
    const note = this.drawn.get(value)?.note;
    const doc = range.startContainer.ownerDocument;
    // (a passage being selected over it ends with a click too)
    if (this.onLink || !note || !doc || !(doc.getSelection()?.isCollapsed ?? true)) return;
    void this.open(note, this.stage ? boxOf(range, doc, this.stage, this.view) : null);
  }
}
