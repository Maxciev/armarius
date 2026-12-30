// The keyboard: where the arrows lead on the wall and in the table, and the list of shortcuts.

import type { TFunction } from "i18next";
import { onMac } from "./mac";

/**
 * Where a key leads from the item at `at`, among `count` items laid out in `cols` columns
 * (one column for the table). Null when the key is not one that moves, or leads nowhere.
 * `page` is how many rows fit in the window; `rtl` turns the left and right arrows round.
 */
export function nextIndex(key: string, at: number, count: number, cols: number, more: { page?: number; rtl?: boolean; ctrl?: boolean } = {}): number | null {
  if (count === 0) return null;
  const last = count - 1;
  const forward = more.rtl ? -1 : 1;
  const rows = Math.max(1, more.page ?? 1);
  let to: number;
  switch (key) {
    case "ArrowRight":
      to = at + forward;
      break;
    case "ArrowLeft":
      to = at - forward;
      break;
    case "ArrowDown":
      // from the row before the last, onto the last book when nothing stands just below
      to = at + cols <= last ? at + cols : Math.floor(at / cols) < Math.floor(last / cols) ? last : at;
      break;
    case "ArrowUp":
      to = at - cols >= 0 ? at - cols : at;
      break;
    case "PageDown":
      to = Math.min(last, at + rows * cols);
      break;
    case "PageUp":
      to = Math.max(at % cols, at - rows * cols);
      break;
    case "Home":
      to = more.ctrl || cols === 1 ? 0 : at - (at % cols);
      break;
    case "End":
      to = more.ctrl || cols === 1 ? last : Math.min(last, at - (at % cols) + cols - 1);
      break;
    default:
      return null;
  }
  to = Math.max(0, Math.min(last, to));
  return to === at ? null : to;
}

/** True while the user is typing somewhere: a letter is then a letter, not a shortcut. */
export function typing(target: EventTarget | null): boolean {
  const element = target as HTMLElement | null;
  if (!element || !element.tagName) return false;
  if (element.isContentEditable) return true;
  if (element.tagName === "TEXTAREA" || element.tagName === "SELECT") return true;
  if (element.tagName !== "INPUT") return false;
  return !["checkbox", "radio", "button", "range", "color", "file"].includes((element as HTMLInputElement).type);
}

/** "?" pressed, as each keyboard writes it (Arabic's, and the wide one of Chinese and Japanese): the list of the shortcuts. */
export function asksShortcuts(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey">): boolean {
  return ["?", "\u061f", "\uff1f"].includes(e.key) && !e.ctrlKey && !e.metaKey;
}

/** The keys whose name changes with the keyboard's language ("Shift" is "Maj" on a French one). */
const NAMED = ["ctrl", "shift", "enter", "space", "delete", "esc"];

/** The keys a Mac's keyboard marks with a sign. ("ctrl", ⌘ there, comes so from `macWords`.) */
const ON_MAC: Record<string, string> = { Alt: "⌥", delete: "⌫" };

/** A key as its cap reads it: the named ones in the user's language, the others as they are. */
export function keyName(t: TFunction, key: string): string {
  if (key in ON_MAC && onMac()) return ON_MAC[key];
  return NAMED.includes(key) ? t(`shortcuts.keys.${key}`) : key;
}

/** Keys held together, as a menu writes them: "Ctrl+F", and ⌘F on a Mac. */
export function chord(t: TFunction, ...keys: string[]): string {
  return keys.map((key) => keyName(t, key)).join(onMac() ? "" : "+");
}

/**
 * The shortcuts, as "?" and Settings list them: the keys (several ways of doing the same thing, each
 * one or more keys held together), and what they do (a key of the translations).
 */
export interface Shortcut {
  keys: string[][];
  does: string;
  /** Listed only once the program keeps a book's notes (`notesKnown`). */
  ofNotes?: true;
}

export const SHORTCUTS: { group: string; list: Shortcut[] }[] = [
  {
    group: "shortcuts.groups.around",
    list: [
      { keys: [["ctrl", "K"]], does: "shortcuts.palette" },
      { keys: [["?"]], does: "shortcuts.show" },
      { keys: [["ctrl", "F"], ["/"]], does: "shortcuts.search" },
      { keys: [["ctrl", "shift", "F"]], does: "text.shortcut" },
      { keys: [["Alt", "←"]], does: "shortcuts.back" },
      { keys: [["Alt", "→"]], does: "shortcuts.forward" },
      { keys: [["esc"]], does: "shortcuts.escape" },
      { keys: [["ctrl", "Z"]], does: "shortcuts.undo" },
      { keys: [["ctrl", "shift", "Z"]], does: "shortcuts.redo" },
    ],
  },
  {
    group: "shortcuts.groups.books",
    list: [
      { keys: [["← → ↑ ↓"]], does: "shortcuts.arrows" },
      { keys: [["enter"]], does: "shortcuts.open" },
      { keys: [["space"]], does: "shortcuts.choose" },
      { keys: [["shift", "← → ↑ ↓"]], does: "shortcuts.extend" },
      { keys: [["ctrl", "A"]], does: "shortcuts.all" },
      { keys: [["shift", "F10"]], does: "shortcuts.menu" },
      { keys: [["E"]], does: "shortcuts.edit" },
      { keys: [["delete"]], does: "shortcuts.remove" },
    ],
  },
  // the reader's own: a tool of `reader/tools.ts` that has a key has its line here
  {
    group: "shortcuts.groups.reader",
    list: [
      { keys: [["← →"]], does: "shortcuts.pageSide" },
      { keys: [["↓"], ["space"]], does: "reading.nextPage" },
      { keys: [["↑"], ["shift", "space"]], does: "reading.previousPage" },
      { keys: [["ctrl", "F"]], does: "reader.search.shortcut" },
      { keys: [["ctrl", "shift", "U"]], does: "reading.aloud.name" },
      { keys: [["ctrl", "0"]], does: "reading.display.wholeKey" },
      { keys: [["F11"]], does: "reading.fullScreen" },
      { keys: [["ctrl", "W"]], does: "shortcuts.closeBook" },
      { keys: [["Alt", "←"]], does: "shortcuts.leaveBook" },
      { keys: [["ctrl", "shift", "N"]], does: "reader.notes.keyList", ofNotes: true },
      { keys: [["ctrl", "B"]], does: "reader.notes.keyMark", ofNotes: true },
    ],
  },
];

/** The shortcuts a Mac has not: Shift+F10 opens no menu there, and F11 is the system's own. */
const NOT_ON_MAC = ["shortcuts.menu", "reading.fullScreen"];

/** The shortcuts of this system. */
export function shortcutsHere(): typeof SHORTCUTS {
  if (!onMac()) return SHORTCUTS;
  return SHORTCUTS.map(({ group, list }) => ({ group, list: list.filter((shortcut) => !NOT_ON_MAC.includes(shortcut.does)) }));
}
