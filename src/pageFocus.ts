// Where the keyboard is once the page changes: at the head of the page come to, whose title a
// screen reader then says; coming back from a book (its page, or reading it), on that book.
// Without it the focus fell on the body, and the keyboard started again from the menu's top.

import { useEffect, useRef, type RefObject } from "react";
import { viewKey, type View } from "./view";

/** How long a page may take to draw its head (a page loaded the first time it is opened, a book's facts). */
const WAIT = 3000;

/** A field typed in outside the page (the search box): the keyboard is the user's, and stays there. */
function typingOutside(at: Element | null, page: Element | null): boolean {
  if (!(at instanceof HTMLElement) || at === document.body) return false;
  if (page?.contains(at)) return false;
  return at.isContentEditable || at instanceof HTMLInputElement || at instanceof HTMLTextAreaElement || at instanceof HTMLSelectElement;
}

/**
 * Gives the focus to what `find` finds, once it is there and no longer waiting for its words
 * (`aria-busy`), for `WAIT` at most; never once the user has put the focus elsewhere or pressed
 * a key or the pointer. `bring`: the page scrolls to it. Returns what stops it.
 */
export function focusWhenThere(find: () => HTMLElement | null, wait = WAIT, bring = false): () => void {
  let done = false;
  const ready = () => {
    const element = find();
    if (!element || element.closest('[aria-busy="true"]')) return false;
    // (a title is no control: it takes the focus without being a stop of Tab)
    if (!element.matches("button, input, select, textarea, a[href], [tabindex]")) element.tabIndex = -1;
    element.focus({ preventScroll: true });
    // (its whole part, from its head: a title alone in sight at the foot of the window says nothing)
    if (bring) (element.closest("section") ?? element).scrollIntoView?.({ block: "start" });
    return true;
  };
  const stop = () => {
    done = true;
    observer.disconnect();
    clearTimeout(timer);
    for (const sign of ["pointerdown", "keydown"] as const) window.removeEventListener(sign, stop, true);
    document.removeEventListener("focusin", moved, true);
  };
  // (the focus given here is no reason to stop; one the user gives is)
  const moved = (e: FocusEvent) => {
    if (e.target instanceof HTMLElement && e.target !== find()) stop();
  };
  const observer = new MutationObserver(() => {
    if (!done && ready()) stop();
  });
  const timer = setTimeout(stop, wait);
  if (ready()) {
    stop();
    return stop;
  }
  observer.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["aria-busy"] });
  for (const sign of ["pointerdown", "keydown"] as const) window.addEventListener(sign, stop, true);
  document.addEventListener("focusin", moved, true);
  return stop;
}

/** The head of what is shown: a book's page, or the page in the window's body. */
function headOf(view: View, scrollRef: RefObject<HTMLElement | null>): HTMLElement | null {
  const page = view.kind === "book" ? document.querySelector<HTMLElement>(".book-layer") : scrollRef.current;
  // ("In the text": in its box, once the index is on)
  return page?.querySelector<HTMLElement>("#text-box") ?? page?.querySelector<HTMLElement>("h1") ?? null;
}

/** The head of the book being read. */
const readingHead = () => document.querySelector<HTMLElement>(".reading-layer:not([data-away]) .reading-title");

/** Puts the keyboard at the head of what is shown, asked by the first stop of Tab (`ToPage.tsx`). */
export function focusHead(view: View, reading: boolean, scrollRef: RefObject<HTMLElement | null>) {
  focusWhenThere(() => (reading ? readingHead() : headOf(view, scrollRef)));
}

/**
 * Moves the focus as the page changes (see the head of this file). `reading` is the book whose
 * tab is shown, if one is: its key among the tabs, and its number in the library.
 */
export function usePageFocus(view: View, reading: { key: string; id: number } | null, scrollRef: RefObject<HTMLElement | null>) {
  const shown = useRef<{ key: string; view: View; reading: { key: string; id: number } | null } | null>(null);
  const key = viewKey(view);
  const readingKey = reading?.key ?? null;
  useEffect(() => {
    const before = shown.current;
    shown.current = { key, view, reading };
    // (the window just opened: nothing to move from)
    if (!before) return;
    // a book's tab shown: the keyboard in the reader, on the book's title
    if (reading) {
      if (reading.key === before.reading?.key) return;
      return focusWhenThere(readingHead);
    }
    if (key === before.key && !before.reading) return;
    // (another part of Settings: the keyboard stays on the list of parts)
    if (view.kind === "settings" && before.view.kind === "settings" && !before.reading) return;
    const page = view.kind === "book" ? document.querySelector(".book-layer") : scrollRef.current;
    if (typingOutside(document.activeElement, page)) return;
    // back from a book (its page, or its reading): on its cover, where the list shows it; else at the page's head
    const left = before.reading ? before.reading.id : before.view.kind === "book" && key !== before.key ? before.view.id : null;
    const card = left !== null && view.kind !== "book" ? scrollRef.current?.querySelector<HTMLElement>(`[data-book="${left}"]`) : null;
    if (card) {
      card.focus({ preventScroll: true });
      // (the book's page goes back to its cover: see "The movement" in 02-base.css)
      card.dataset.back = "";
      card.addEventListener("animationend", () => delete card.dataset.back, { once: true });
      setTimeout(() => delete card.dataset.back, 1000);
      return;
    }
    // (a gesture that lacked something led here: what is to be set up is brought in sight)
    if (view.kind === "settings" && view.at) return focusWhenThere(() => scrollRef.current?.querySelector<HTMLElement>(`#t-${view.at}`) ?? null, WAIT, true);
    return focusWhenThere(() => headOf(view, scrollRef));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the view is read when its key changes: the same page drawn again moves nothing
  }, [key, readingKey, scrollRef]);
}
