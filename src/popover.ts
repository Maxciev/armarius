import { useEffect, type RefObject } from "react";
import { useLatest } from "./latest";

/** Closes a small panel opened from a button: a click outside it, or Escape. */
export function useDismiss(open: boolean, close: () => void, box: RefObject<HTMLElement | null>) {
  // (often new at each drawing: the listeners are set while the panel is open)
  const latest = useLatest(close);
  useEffect(() => {
    if (!open) return;
    const outside = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) latest.current();
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") latest.current();
    };
    document.addEventListener("mousedown", outside);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("mousedown", outside);
      document.removeEventListener("keydown", escape);
    };
  }, [open, box, latest]);
}

/**
 * Escape, for what is open in the page itself (a form): heard wherever the keyboard is, and taken
 * from the page's own keys (`gestures.ts`). Not while something is over the page, which the same
 * key closes, nor in the middle of a word being composed.
 */
export function useEscape(on: boolean, run: () => void) {
  const latest = useLatest(run);
  useEffect(() => {
    if (!on) return;
    // (seen before anything else hears the key: a panel that closes itself on it is gone after)
    let over = false;
    const before = () => {
      over = layered();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing || over || layered()) return;
      e.preventDefault();
      latest.current();
    };
    window.addEventListener("keydown", before, true);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("keydown", before, true);
      window.removeEventListener("keydown", key);
    };
  }, [on, latest]);
}

/**
 * What marks a panel laid over the page (a menu, the filters, the tips, the shelves): while one
 * is open, the page's own keys (Escape, Delete, Ctrl+A, back and forward) are not live.
 */
export const OVER = { "data-over": "" } as const;

/** True while something is open over the page and has the keyboard to itself. */
export function layered(): boolean {
  return !!document.querySelector('[aria-modal="true"], [data-over]');
}
