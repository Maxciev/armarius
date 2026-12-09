// The words typed in the search box, outside `App` (session 25 of the audit): a key draws the box
// again, not the whole window. What hears them (the question, the pages that list series and
// authors) listens here; the window is drawn again when the answer comes.

import { createContext, useCallback, useContext, useSyncExternalStore } from "react";

/** How the words changed: typed key by key (asked once the keys stop), or put there at once (back, a shelf's search, a tip). */
export type HowTyped = "typed" | "set";

type Listener = (words: string, how: HowTyped) => void;

export class Typed {
  private words = "";
  private listeners = new Set<Listener>();

  get = (): string => this.words;

  set = (words: string, how: HowTyped = "set") => {
    if (words === this.words) return;
    this.words = words;
    for (const listener of [...this.listeners]) listener(words, how);
  };

  listen = (listener: Listener): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };
}

/** The window's words typed: given by `App` to what draws with them. */
export const TypedContext = createContext<Typed>(new Typed());

/** The words typed, for what is drawn with them (the box, a page's list): drawn again at each key. */
export function useTyped(): string {
  const typed = useContext(TypedContext);
  const subscribe = useCallback((draw: () => void) => typed.listen(() => draw()), [typed]);
  return useSyncExternalStore(subscribe, typed.get);
}
