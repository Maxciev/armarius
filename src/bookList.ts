// What the wall of covers and the table share: choosing several books with the mouse and the
// keyboard, the arrows, the right-click menu. Each draws its own items and spreads `item()` on them.
// Both hold the books' numbers in order, not the books (session 25 of the audit): a choice, a
// range, the arrows and Ctrl+A go by numbers, and need no book's line.

import { useEffect, useMemo, useRef, useState, type FocusEvent, type KeyboardEvent, type MouseEvent, type RefObject } from "react";
import { useLatest } from "./latest";
import { onMac } from "./mac";
import { onPhone } from "./phone";
import type { Book } from "./types";
import { nextIndex } from "./keys";
import { ranged, toggled, type Selection } from "./selection";

/** Where on the screen a menu opens. */
export interface Point {
  x: number;
  y: number;
}

/** What a list's rows have: a number (a book of the library's, or a line of another list). */
export interface Numbered {
  id: number;
}

export interface BookListProps<R extends Numbered = Book> {
  onOpen: (book: R) => void;
  /** The books chosen; without it books cannot be chosen (a library that is only read). */
  selection?: Selection;
  onSelection?: (next: Selection) => void;
  /** A right click, or the menu key, on a book. */
  onMenu?: (book: R, at: Point) => void;
  /** The books shown answer an older search: the new answer is awaited (marked, for the eye and for a screen reader). */
  awaited?: boolean;
  /** Where the list was left, kept as the number of the book at its top (see `KeptPlace`). */
  kept?: KeptPlace;
}

/**
 * Where a list of books is, as a book's number: the book at the top of the page. "Back" and
 * "forward" bring the list back to that book, wherever the question puts it now.
 */
export class KeptPlace {
  private first: (() => number | null) | null = null;
  private book: number | null = null;

  /** The list drawn says how to find the book at its top; what it gives back forgets that. */
  showing(top: () => number | null): () => void {
    this.first = top;
    return () => {
      if (this.first === top) this.first = null;
    };
  }

  /** The book at the top of the list drawn now, if a list is drawn. */
  top(): number | null {
    return this.first?.() ?? null;
  }

  /** A book to bring to the top once the list holds the answer (null: none). */
  bringBack(book: number | null) {
    this.book = book;
  }

  /** The book to bring back, still awaited. */
  awaited(): number | null {
    return this.book;
  }

  /** The book to bring back, taken by the list that brings it: asked once. */
  take(): number | null {
    const book = this.book;
    this.book = null;
    return book;
  }
}

interface Options<R extends Numbered> extends BookListProps<R> {
  /** The books' numbers, in the order they are shown. */
  ids: readonly number[];
  /** What holds the items. */
  box: RefObject<HTMLElement | null>;
  cols: number;
  /** How many rows fit in the window. */
  page: () => number;
  /** Where a key leads, when the rows do not all hold as many items (else `nextIndex`). */
  lead?: (key: string, at: number, more: { page?: number; rtl?: boolean; ctrl?: boolean }) => number | null;
  /** Brings the item into view, so that it is drawn and can take the keyboard. */
  reveal: (index: number) => void;
}

/**
 * What a click and a right click on an item do. The same object from one drawing to the next,
 * so that an item drawn again for nothing can be skipped (`BookCard` is memoized).
 */
export interface ListHandlers<R extends Numbered = Book> {
  click: (book: R, e: MouseEvent<HTMLElement>) => void;
  menu?: (book: R, e: MouseEvent<HTMLElement>) => void;
}

/** Where an item stands in the list: its place, whether Tab stops at it, whether it is chosen. */
export interface ListPlace {
  index: number;
  stop: boolean;
  chosen: boolean;
}

/**
 * On a list whose `data-book` are numbers of its own (the files of an e-reader, the lines of a
 * batch): they name no book of the library, or another one.
 */
export const OWN_NUMBERS = { "data-own-numbers": "" };

/** The library's number of the book an element is in (0: none, or a list with numbers of its own). */
export function libraryBookAt(target: EventTarget | null): number {
  const item = (target as HTMLElement | null)?.closest?.<HTMLElement>("[data-book]");
  return item && !item.closest("[data-own-numbers]") ? Number(item.dataset.book) || 0 : 0;
}

/** What an item's button takes, from its place and the list's handlers. */
export function itemProps<R extends Numbered>(book: R, place: ListPlace, on: ListHandlers<R>) {
  const menu = on.menu;
  return {
    "data-index": place.index,
    "data-book": book.id,
    "data-chosen": place.chosen || undefined,
    tabIndex: place.stop ? 0 : -1,
    // Shift (or Ctrl) and a click choose books: the press must not begin a selection of words,
    // nor stretch one begun before to here (the cards' titles between were selected, session 57)
    onMouseDown: (e: MouseEvent<HTMLElement>) => {
      if (e.button !== 0 || !(e.shiftKey || e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      e.currentTarget.focus({ preventScroll: true });
    },
    onClick: (e: MouseEvent<HTMLElement>) => on.click(book, e),
    onContextMenu: menu ? (e: MouseEvent<HTMLElement>) => menu(book, e) : undefined,
  };
}

/** Where a menu asked from the keyboard opens: on the item itself. */
export function menuPoint(e: MouseEvent<HTMLElement>): Point {
  const box = e.currentTarget.getBoundingClientRect();
  const inside = e.clientX >= box.left && e.clientX <= box.right && e.clientY >= box.top && e.clientY <= box.bottom;
  // (the menu key gives no place, or the corner of the window)
  return inside && (e.clientX || e.clientY) ? { x: e.clientX, y: e.clientY } : { x: box.left + Math.min(box.width / 2, 60), y: box.top + Math.min(box.height / 2, 60) };
}

/**
 * The arrows in a grid drawn whole (the series, the authors, the books of a series): from one
 * of its buttons to the next, the one above, the one below.
 */
export function gridArrows(e: KeyboardEvent<HTMLElement>) {
  if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  const items = [...e.currentTarget.children].filter((child): child is HTMLElement => child instanceof HTMLButtonElement);
  const at = items.indexOf(document.activeElement as HTMLElement);
  if (at < 0) return;
  // as many columns as there are items on the first line
  const top = items[0].offsetTop;
  const wrap = items.findIndex((one) => one.offsetTop !== top);
  const cols = wrap < 0 ? items.length : wrap;
  const height = items[0].offsetHeight || 1;
  const page = Math.floor((e.currentTarget.closest<HTMLElement>(".content")?.clientHeight ?? height) / height);
  const to = nextIndex(e.key, at, items.length, cols, { page, rtl: getComputedStyle(e.currentTarget).direction === "rtl" });
  if (to === null) return;
  e.preventDefault();
  items[to].focus();
}

export function useBookList<R extends Numbered = Book>({ ids, box, cols, page, lead, reveal, onOpen, selection, onSelection, onMenu }: Options<R>) {
  // the book the keyboard is on: the only one Tab stops at
  const [cursor, setCursor] = useState<number | null>(null);
  // the item that takes the keyboard once it is drawn
  const wanted = useRef<number | null>(null);
  useEffect(() => {
    if (wanted.current === null) return;
    const element = box.current?.querySelector<HTMLElement>(`[data-index="${wanted.current}"]`);
    if (!element) return;
    wanted.current = null;
    element.focus({ preventScroll: true });
  });

  const canChoose = !!selection && !!onSelection;

  const choose = (id: number, e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }) => {
    if (!selection || !onSelection) return;
    onSelection(e.shiftKey ? ranged(selection, ids, id, { from: cursor, keep: e.ctrlKey || e.metaKey }) : toggled(selection, id));
    setCursor(id);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    // (Alt and an arrow is "back" and "forward")
    if (e.altKey || e.metaKey) return;
    const element = (e.target as HTMLElement).closest<HTMLElement>("[data-index]");
    if (!element) return;
    const at = Number(element.dataset.index);
    const id = ids[at];
    if (id === undefined) return;
    if (e.key === " ") {
      // the space bar chooses; Enter opens
      e.preventDefault();
      if (canChoose) choose(id, { shiftKey: false, ctrlKey: true, metaKey: false });
      return;
    }
    if (e.ctrlKey && e.key !== "Home" && e.key !== "End") return;
    const more = { page: page(), rtl: getComputedStyle(element).direction === "rtl", ctrl: e.ctrlKey };
    const to = lead ? lead(e.key, at, more) : nextIndex(e.key, at, ids.length, cols, more);
    if (to === null) {
      // an arrow at the end of the wall moves nothing, the page included
      if (e.key.startsWith("Arrow")) e.preventDefault();
      return;
    }
    e.preventDefault();
    if (e.shiftKey && selection && onSelection) onSelection(ranged(selection, ids, ids[to], { from: id }));
    // moving without Shift: the next range starts where the keyboard is, not where the last one did
    else if (selection?.anchor != null && onSelection) onSelection({ ids: selection.ids, anchor: null });
    setCursor(ids[to]);
    wanted.current = to;
    reveal(to);
  };

  /** The space bar would also "click" the button when released. */
  const onKeyUp = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key === " " && (e.target as HTMLElement).closest("[data-index]")) e.preventDefault();
  };

  const onFocus = (e: FocusEvent<HTMLElement>) => {
    const id = Number((e.target as HTMLElement).closest<HTMLElement>("[data-book]")?.dataset.book);
    if (id) setCursor(id);
  };

  // where the book the keyboard is on stands: looked for when the list or that book changes, not at each drawing
  const at = useMemo(() => {
    const found = cursor === null ? -1 : ids.indexOf(cursor);
    return found < 0 ? undefined : found;
  }, [ids, cursor]);

  // (what the handlers do with the latest drawing: they themselves stay the same)
  const latest = useLatest({ canChoose, choosing: !!selection?.ids.size, choose, onOpen, onMenu });
  const hasMenu = !!onMenu;
  const handlers = useMemo<ListHandlers<R>>(
    () => ({
      click: (book, e) => {
        // (on a Mac, Ctrl and a click are the right click: the menu's)
        if (e.ctrlKey && !e.metaKey && onMac()) return;
        const now = latest.current;
        // the round mark on a cover chooses it too, without a key held
        const mark = !!(e.target as HTMLElement).closest("[data-pick]");
        // (a phone has no key to hold: once a book is chosen, a tap chooses the others)
        const more = onPhone() && now.choosing;
        if (now.canChoose && (mark || more || e.ctrlKey || e.metaKey || e.shiftKey)) {
          e.preventDefault();
          now.choose(book.id, e);
        } else now.onOpen(book);
      },
      menu: hasMenu
        ? (book, e) => {
            e.preventDefault();
            setCursor(book.id);
            latest.current.onMenu?.(book, menuPoint(e));
          }
        : undefined,
    }),
    [hasMenu, latest],
  );

  /**
   * Where each item stands. `drawn` is the first and the last index drawn: Tab stops at the book
   * the keyboard is on, or at the first one drawn when that book is not drawn (scrolled away,
   * filtered out), so that one cover is always reachable.
   */
  const place = (id: number, index: number, drawn: [number, number]): ListPlace => {
    const stop = at !== undefined && at >= drawn[0] && at <= drawn[1] ? at : drawn[0];
    return { index, stop: index === stop, chosen: !!selection?.ids.has(id) };
  };

  return { place, handlers, onKeyDown, onKeyUp, onFocus, canChoose, choosing: !!selection?.ids.size };
}

export type BookListItem = ReturnType<typeof itemProps>;
