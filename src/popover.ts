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
 * What marks a panel laid over the page (a menu, the filters, the tips, the shelves): while one
 * is open, the page's own keys (Escape, Delete, Ctrl+A, back and forward) are not live.
 */
export const OVER = { "data-over": "" } as const;

/** True while something is open over the page and has the keyboard to itself. */
export function layered(): boolean {
  return !!document.querySelector('[aria-modal="true"], [data-over]');
}
