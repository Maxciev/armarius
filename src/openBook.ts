// The book whose page is open, as the palette (Ctrl+K) acts on it: the page itself says what can be
// done to its book now (`components/BookPage.tsx`), so that an action chosen by its name goes
// through the page's own button, with the question it asks, and the page shows what changed.

import { useSyncExternalStore } from "react";
import type { MenuItem } from "./components/ContextMenu";

export interface OpenBook {
  title: string;
  /** None while its card is typed in, or its covers chosen. */
  items: MenuItem[];
}

let open: OpenBook | null = null;
const watchers = new Set<() => void>();

/** The page says what it offers, at each of its drawings (null: it is closed). */
export function offerOpenBook(next: OpenBook | null): void {
  open = next;
  for (const tell of watchers) tell();
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** What the page of the book open offers; null when none is open, or not read yet. */
export function useOpenBook(): OpenBook | null {
  return useSyncExternalStore(watch, () => open);
}
