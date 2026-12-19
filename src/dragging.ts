// Books dragged from the wall or the table onto a shelf, or onto the e-reader, in the menu's column:
// the book under the pointer, or all the books chosen when it is one of them. While they are
// dragged a small picture of the cover follows the pointer (with the number of books when there
// are several) and the column shows where they can be dropped; once dropped, a message says what
// was done (with "Undo" for a shelf). The keyboard does the same from the right-click menu
// ("Shelves…", "Send to …"): nothing is done by dragging alone.
//
// The drag is the page's own, made with the pointer's events (session 45 of the audit): the page's
// `drag` and `drop` are not used, since Tauri takes the window's drops for itself (the files
// dragged from the system, `useAdding.ts`) and WebView2 then gives the page no `drop`. So one code
// serves the window, the browser and the tests. It begins once the pointer has moved a few pixels
// with its button held, so that a click stays a click (and Ctrl and Shift still choose); Escape
// gives it up.
//
// What is dragged is kept here, out of the books' drawing: a drag draws the menu's column again
// when it begins and ends, never the covers or the rows. Meanwhile only the picture moves, and the
// entry under the pointer is marked on the element itself.

import { useSyncExternalStore, type PointerEvent as ReactPointerEvent } from "react";
import i18n from "i18next";
import type { ReaderDevice } from "./types";
import { askPlugged } from "./plugged";

/** How far the pointer moves, its button held, before a press becomes a drag (CSS pixels). */
export const DRAG_AFTER = 5;
/** How near the top or the bottom of the menu's column the pointer scrolls it (CSS pixels). */
const SCROLL_EDGE = 40;
/** How fast the column scrolls at its very edge (pixels a frame). */
const SCROLL_STEP = 14;

/** Where the books come from: the page's books chosen, and whether they can be changed. */
interface Source {
  editable: boolean;
  /** The numbers of the books chosen, in the order shown. */
  chosen: () => number[];
}

/** What a drop does: set by the window once, with what it can do to the books. */
export interface Targets {
  /** On a shelf: put there, or said why not (a smart shelf takes none). */
  onShelf: (shelf: string, ids: number[]) => void;
  onReader: (reader: ReaderDevice, ids: number[]) => void;
  /** On "Shelves", the entry of all the shelves: the shelves made by hand offered where the books were let go. */
  onShelves: (ids: number[], at: { x: number; y: number }) => void;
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

/** Where books can be dropped. */
export type DropPlace = { kind: "shelf"; shelf: string } | { kind: "reader"; reader: ReaderDevice } | { kind: "shelves" };

/** The places to drop on drawn now, by the key their entry carries (`data-drop-key`). */
const places = new Map<string, DropPlace>();

function keyOf(place: DropPlace): string {
  return place.kind === "shelf" ? `shelf:${place.shelf}` : place.kind;
}

// ---------------------------------------------------------------- The press and the drag

/** A press on a book not yet a drag, or a drag under way: what it needs to go on. */
interface Press {
  book: number;
  pointer: number;
  x: number;
  y: number;
  /** The cover or the row pressed, for its picture. */
  from: HTMLElement;
  /** Set once the press has become a drag. */
  picture: HTMLElement | null;
  /** The entry the pointer is over, marked so. */
  over: HTMLElement | null;
  /** The menu's column, how fast it is scrolled now (0: not), and where the pointer was last. */
  column: HTMLElement | null;
  at: [number, number];
  scrolling: number;
  frame: number;
}

let press: Press | null = null;

/**
 * A book is pressed (`pointerdown` on its cover or its row). Nothing happens yet: a drag begins
 * once the pointer has moved `DRAG_AFTER` pixels with the button held; a click stays a click.
 */
export function pressBook(e: ReactPointerEvent<HTMLElement>, book: number): void {
  // (the main button of a mouse or a pen: a finger scrolls the wall)
  if (e.button !== 0 || e.pointerType === "touch" || !source || press) return;
  press = { book, pointer: e.pointerId, x: e.clientX, y: e.clientY, from: e.currentTarget, picture: null, over: null, column: null, at: [e.clientX, e.clientY], scrolling: 0, frame: 0 };
  window.addEventListener("pointermove", moved, true);
  window.addEventListener("pointerup", released, true);
  window.addEventListener("pointercancel", cancelled, true);
  window.addEventListener("keydown", keyed, true);
  window.addEventListener("blur", cancelled);
}

/** The books a drag from `book` takes: it, or the books chosen when it is one of them. */
function booksFrom(book: number): number[] {
  const chosen = source?.chosen() ?? [];
  return chosen.includes(book) ? chosen : [book];
}

function begin(now: Press) {
  if (!source) return stop();
  const ids = booksFrom(now.book);
  now.picture = pictureOf(now.from, ids.length);
  document.body.appendChild(now.picture);
  now.column = document.querySelector<HTMLElement>(".sidebar-scroll");
  set({ ids, editable: source.editable });
  // (the reader is looked for now: it is shown as a place to drop as soon as it answers)
  void askPlugged();
}

/**
 * The picture under the pointer: the cover pressed, small (a row's title when it has none), and
 * the number of books when there are several.
 */
function pictureOf(from: HTMLElement, count: number): HTMLElement {
  const picture = document.createElement("div");
  picture.className = "drag-picture";
  picture.setAttribute("aria-hidden", "true");
  const cover = from.querySelector<HTMLImageElement>(".cover img");
  if (cover?.currentSrc || cover?.src) {
    const image = document.createElement("img");
    image.src = cover.currentSrc || cover.src;
    image.alt = "";
    image.draggable = false;
    picture.appendChild(image);
  } else {
    const title = document.createElement("span");
    title.className = "drag-picture-title";
    title.textContent = (from.querySelector(".cover-missing, .book-title, [role=cell]")?.textContent ?? from.title.split("\n")[0] ?? "").trim();
    picture.appendChild(title);
  }
  if (count > 1) {
    const badge = document.createElement("span");
    badge.className = "drag-picture-count";
    badge.textContent = i18n.t("count.books", { count, n: new Intl.NumberFormat(i18n.language).format(count) });
    picture.appendChild(badge);
  }
  return picture;
}

function moved(e: PointerEvent) {
  const now = press;
  if (!now || e.pointerId !== now.pointer) return;
  // (the button let go outside the window, its `pointerup` lost: given up, nothing dropped)
  if (!(e.buttons & 1)) return stop();
  if (!now.picture) {
    if (Math.hypot(e.clientX - now.x, e.clientY - now.y) < DRAG_AFTER) return;
    begin(now);
    if (!now.picture) return;
  }
  e.preventDefault();
  now.picture.style.transform = `translate(${e.clientX}px, ${e.clientY}px)`;
  now.at = [e.clientX, e.clientY];
  mark(now, entryAt(under(e)));
  scrollColumn(now, e.clientX, e.clientY);
}

/**
 * What is under the pointer, by where it is, not by the event's target: a pointer captured (a
 * pen's, or one an element took) sends every event to the element pressed, the cover, whatever
 * it is over. The picture that follows the pointer takes no pointer: it is not found.
 */
function under(e: PointerEvent): EventTarget | null {
  return document.elementFromPoint?.(e.clientX, e.clientY) ?? e.target;
}

/** The entry that takes the books, of what is under the pointer, if any. */
function entryAt(under: EventTarget | null): HTMLElement | null {
  return under instanceof Element ? under.closest<HTMLElement>("[data-drop-key]") : null;
}

function mark(now: Press, entry: HTMLElement | null) {
  if (entry === now.over) return;
  if (now.over) now.over.dataset.drop = "";
  now.over = entry;
  if (entry) entry.dataset.drop = "over";
}

/** The menu's column scrolls while the pointer is near its top or its bottom. */
function scrollColumn(now: Press, x: number, y: number) {
  const column = now.column;
  let speed = 0;
  if (column && column.scrollHeight > column.clientHeight) {
    const box = column.getBoundingClientRect();
    if (x >= box.left && x <= box.right) {
      if (y < box.top + SCROLL_EDGE && y >= box.top - SCROLL_EDGE) speed = -Math.ceil((SCROLL_STEP * (box.top + SCROLL_EDGE - y)) / (2 * SCROLL_EDGE));
      else if (y > box.bottom - SCROLL_EDGE && y <= box.bottom + SCROLL_EDGE) speed = Math.ceil((SCROLL_STEP * (y - (box.bottom - SCROLL_EDGE))) / (2 * SCROLL_EDGE));
    }
  }
  now.scrolling = speed;
  if (speed && !now.frame) {
    const step = () => {
      if (press !== now || !now.scrolling || !now.column) {
        now.frame = 0;
        return;
      }
      now.column.scrollTop += now.scrolling;
      // (the column moves under a pointer that does not: the entry under it is another)
      mark(now, entryAt(document.elementFromPoint?.(now.at[0], now.at[1]) ?? null));
      now.frame = requestAnimationFrame(step);
    };
    now.frame = requestAnimationFrame(step);
  }
}

function released(e: PointerEvent) {
  const now = press;
  if (!now || e.pointerId !== now.pointer) return;
  if (!now.picture) return stop();
  // the click that follows the button let go is the drag's, not a click on what is under it
  swallowClick();
  const entry = entryAt(under(e)) ?? now.over;
  const place = entry ? places.get(entry.dataset.dropKey ?? "") : undefined;
  if (place) dropOn(place, { x: e.clientX, y: e.clientY });
  stop();
}

function cancelled() {
  if (press) stop();
}

function keyed(e: KeyboardEvent) {
  if (!press?.picture || e.key !== "Escape") return;
  // (Escape gives the drag up, and nothing else: the books chosen stay chosen)
  e.preventDefault();
  e.stopPropagation();
  stop();
}

function swallowClick() {
  const swallow = (e: MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
  };
  window.addEventListener("click", swallow, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", swallow, true), 0);
}

/** The press or the drag is over, dropped or not: everything it set up goes. */
function stop() {
  const now = press;
  press = null;
  window.removeEventListener("pointermove", moved, true);
  window.removeEventListener("pointerup", released, true);
  window.removeEventListener("pointercancel", cancelled, true);
  window.removeEventListener("keydown", keyed, true);
  window.removeEventListener("blur", cancelled);
  if (now) {
    if (now.frame) cancelAnimationFrame(now.frame);
    if (now.over) now.over.dataset.drop = "";
    now.picture?.remove();
  }
  set(null);
}

/** The drag ended, dropped or not (also said by the tests between two of them). */
export function dragEnded(): void {
  stop();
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

/** Whether the books dragged can go there: a shelf only for books that can be changed. */
export function canDrop(now: Dragged | null, place: DropPlace): boolean {
  return !!now && (place.kind === "reader" || now.editable);
}

/** Drops the books dragged there: what the window does with them says what was done. */
export function dropOn(place: DropPlace, at: { x: number; y: number } = { x: 0, y: 0 }): boolean {
  const now = dragged;
  if (!now || !targets || !canDrop(now, place)) return false;
  set(null);
  if (place.kind === "shelf") targets.onShelf(place.shelf, now.ids);
  else if (place.kind === "shelves") targets.onShelves(now.ids, at);
  else targets.onReader(place.reader, now.ids);
  return true;
}

/**
 * What an entry of the menu's column takes to be a place to drop on, while books are dragged:
 * marked as one (`data-drop`), and as the one under the pointer (`data-drop="over"`, set by the
 * drag itself, not by a drawing). With `marked` false, a place that takes no book but says why
 * when they are let go on it (a smart shelf): not marked, so that nothing there is let go in silence.
 */
export function dropProps(now: Dragged | null, place: DropPlace, marked = true) {
  if (!canDrop(now, place)) return {};
  const key = keyOf(place);
  places.set(key, place);
  return marked ? { "data-drop": "", "data-drop-key": key } : { "data-drop-key": key };
}
