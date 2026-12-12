// Books dragged from the wall or the table onto a shelf, or onto the e-reader, in the menu's column:
// the book under the pointer, or all the books chosen when it is one of them. While they are
// dragged the column shows where they can be dropped; once dropped, a message says what was done
// (with "Undo" for a shelf). The keyboard does the same from the right-click menu ("Shelves…",
// "Send to …"): nothing is done by dragging alone.
//
// What is dragged is kept here, out of the books' drawing: a drag draws the menu's column again,
// never the covers or the rows (the wall's frames stay as session 26 left them).

import { useSyncExternalStore, type DragEvent } from "react";
import i18n from "i18next";
import type { ReaderDevice } from "./types";
import { askPlugged } from "./plugged";

/** The kind of what is dragged, for the system: no text, so a field it is dropped on takes nothing. */
const BOOKS = "application/x-armarius-books";

/** Where the books come from: the page's books chosen, and whether they can be changed. */
interface Source {
  editable: boolean;
  /** The numbers of the books chosen, in the order shown. */
  chosen: () => number[];
}

/** What a drop does: set by the window once, with what it can do to the books. */
export interface Targets {
  onShelf: (shelf: string, ids: number[]) => void;
  onReader: (reader: ReaderDevice, ids: number[]) => void;
}

/** The books being dragged, and whether they can be put on a shelf. */
export interface Dragged {
  ids: number[];
  editable: boolean;
}

let source: Source | null = null;
let targets: Targets | null = null;
let dragged: Dragged | null = null;
const watchers = new Set<() => void>();

function set(next: Dragged | null) {
  if (next === dragged) return;
  dragged = next;
  for (const tell of watchers) tell();
}

/** The page of books shown says what is chosen on it (null: no page of books). */
export function offerBooks(next: Source | null): void {
  source = next;
}

/** The window says what a drop does. */
export function takeDrops(next: Targets | null): void {
  targets = next;
}

/** The books being dragged now. */
export function draggedNow(): Dragged | null {
  return dragged;
}

/**
 * A book begins to be dragged (`dragstart` on its cover or its row): it, or the books chosen when
 * it is one of them. Several books are shown under the pointer as their count.
 */
export function dragBook(e: DragEvent<HTMLElement>, book: number): void {
  if (!source) {
    e.preventDefault();
    return;
  }
  const chosen = source.chosen();
  const ids = chosen.includes(book) ? chosen : [book];
  e.dataTransfer.effectAllowed = "copy";
  e.dataTransfer.setData(BOOKS, ids.join(","));
  if (ids.length > 1) {
    const badge = document.createElement("div");
    badge.className = "drag-books";
    badge.textContent = i18n.t("count.books", { count: ids.length, n: new Intl.NumberFormat(i18n.language).format(ids.length) });
    document.body.appendChild(badge);
    e.dataTransfer.setDragImage(badge, -12, -12);
    // (the system takes its picture at once: the badge is no longer needed)
    setTimeout(() => badge.remove(), 0);
  }
  set({ ids, editable: source.editable });
  // (the reader is looked for now: it is shown as a place to drop as soon as it answers)
  void askPlugged();
  watchEnd();
}

/** The drag ended, dropped or not. */
export function dragEnded(): void {
  set(null);
}

let watchingEnd = false;
/**
 * A drag's end is heard on the window too: the cover it began on may have left the wall meanwhile
 * (it scrolled), and its own `dragend` goes nowhere.
 */
function watchEnd() {
  if (watchingEnd) return;
  watchingEnd = true;
  // (no pointer moves while the system drags: once it has begun, one that moves means it is over)
  const begun = () => window.addEventListener("pointermove", end, true);
  const end = () => {
    watchingEnd = false;
    window.removeEventListener("dragover", begun, true);
    window.removeEventListener("dragend", end, true);
    window.removeEventListener("drop", end, true);
    window.removeEventListener("pointermove", end, true);
    // (after the drop's own handler, which needs what was dragged)
    setTimeout(dragEnded, 0);
  };
  window.addEventListener("dragover", begun, { capture: true, once: true });
  window.addEventListener("dragend", end, true);
  window.addEventListener("drop", end, true);
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** The books being dragged, drawn again when a drag begins or ends. */
export function useDragged(): Dragged | null {
  return useSyncExternalStore(watch, () => dragged);
}

/** Where books can be dropped. */
export type DropPlace = { kind: "shelf"; shelf: string } | { kind: "reader"; reader: ReaderDevice };

/** Whether the books dragged can go there: a shelf only for books that can be changed. */
export function canDrop(now: Dragged | null, place: DropPlace): boolean {
  return !!now && (place.kind === "reader" || now.editable);
}

/** Drops the books dragged there: what the window does with them says what was done. */
export function dropOn(place: DropPlace): boolean {
  const now = dragged;
  if (!now || !targets || !canDrop(now, place)) return false;
  set(null);
  if (place.kind === "shelf") targets.onShelf(place.shelf, now.ids);
  else targets.onReader(place.reader, now.ids);
  return true;
}

/**
 * What an entry of the menu's column takes to be a place to drop on, while books are dragged:
 * marked as one (`data-drop`), and as the one under the pointer (`data-drop="over"`).
 */
export function dropProps(now: Dragged | null, place: DropPlace) {
  if (!canDrop(now, place)) return {};
  return {
    "data-drop": "",
    onDragEnter: (e: DragEvent<HTMLElement>) => {
      e.preventDefault();
      e.currentTarget.dataset.drop = "over";
    },
    onDragOver: (e: DragEvent<HTMLElement>) => {
      e.preventDefault();
      e.dataTransfer.dropEffect = "copy";
    },
    onDragLeave: (e: DragEvent<HTMLElement>) => {
      // (not when the pointer goes over the entry's own count)
      if (!e.currentTarget.contains(e.relatedTarget as Node | null)) e.currentTarget.dataset.drop = "";
    },
    onDrop: (e: DragEvent<HTMLElement>) => {
      e.preventDefault();
      dropOn(place);
    },
  };
}
