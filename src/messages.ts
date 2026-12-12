// What happened, said in one place. Every page says something the same way: `say` for what was
// done, `sayFailed` for what could not be. Each message is kept in a list for as long as the
// window is open: the newest shows at the bottom of the page, the ones before stay within reach
// (the button "Messages" at the bottom of the menu, `components/Messages.tsx`). Nothing is sent
// anywhere and nothing is kept once the window closes.
//
// These are plain functions, not a hook: a page, a hook or a module with no page at all
// (`enhancing.ts`) can say something.

import { useSyncExternalStore } from "react";
import { errorMessage } from "./library";

/** What to do next, offered beside a message: a button. */
export interface Next {
  label: string;
  run: () => void;
}

export interface Said {
  id: number;
  /** When it was said (milliseconds, as `Date.now()`). */
  at: number;
  /** The sentence. */
  text: string;
  /** What it was about (a book's title, a shelf, a reader…), when it was about one thing. */
  about?: string;
  /** For a failure: what the system or the Rust side said, in the user's language. */
  detail?: string;
  failed: boolean;
  next?: Next;
  /** Messages said with the same `once` are said once (see `sayAgain`). */
  once?: string;
}

export interface SayOptions {
  about?: string;
  next?: Next;
  /**
   * A failure that may come again and again (at each page turned, say) is said the first time
   * only, until `sayAgain` is called with the same key (the next time it worked).
   */
  once?: string;
}

/** The list is kept short: the oldest go once there are this many. */
const KEPT = 100;

interface State {
  /** Newest first. */
  list: Said[];
  /** The message shown at the bottom of the page, if any. */
  shown: number | null;
  /** Failures said since the list was last looked at. */
  unseen: number;
}

let state: State = { list: [], shown: null, unseen: 0 };
let counter = 0;
const held = new Set<string>();
const watchers = new Set<() => void>();

function set(next: State) {
  state = next;
  for (const tell of watchers) tell();
}

function add(message: Omit<Said, "id" | "at">) {
  if (message.once) {
    if (held.has(message.once)) return;
    held.add(message.once);
  }
  const said: Said = { ...message, id: ++counter, at: Date.now() };
  set({ list: [said, ...state.list].slice(0, KEPT), shown: said.id, unseen: state.unseen + (said.failed ? 1 : 0) });
}

/** Says what was done. */
export function say(text: string, options: SayOptions = {}): void {
  add({ text, failed: false, ...options });
}

/**
 * Says what could not be done. `text` says what failed in words of the window ("The place reached
 * in this book was not saved"); `error`, when there is one, is what the system said, shown under it.
 */
export function sayFailed(text: string, error?: unknown, options: SayOptions = {}): void {
  add({ text, detail: error === undefined ? undefined : errorMessage(error), failed: true, ...options });
}

/**
 * What was said with this `once` may be said again (it worked since); still shown at the bottom of
 * the page, it goes: it no longer holds.
 */
export function sayAgain(once: string): void {
  if (!held.delete(once)) return;
  const shown = state.list.find((m) => m.id === state.shown);
  if (shown?.once === once) set({ ...state, shown: null });
}

/** The message at the bottom of the page goes (it stays in the list). */
export function putAway(id?: number): void {
  if (state.shown !== null && (id === undefined || state.shown === id)) set({ ...state, shown: null });
}

/** The list was looked at: no failure is waiting to be seen any more. */
export function seen(): void {
  if (state.unseen) set({ ...state, unseen: 0 });
}

/** Empties the list (and, for the tests, forgets everything). */
export function forgetAll(): void {
  held.clear();
  set({ list: [], shown: null, unseen: 0 });
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** The list, drawn again each time something is said. */
export function useSaid(): State {
  return useSyncExternalStore(watch, () => state);
}

/** The messages as they are now, outside a page (newest first). */
export function saidNow(): readonly Said[] {
  return state.list;
}
