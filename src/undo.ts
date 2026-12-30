// Ctrl+Z: the journal of gestures kept by the Rust side (`folder/undo.rs`), as the window uses it.
// A gesture (a book edited, books marked read, removed, put on a shelf…) is said with "Undo"
// beside it (`sayDone`); Ctrl+Z takes back the newest one, Ctrl+Shift+Z does it again
// (`useWindowKeys` in `gestures.ts`). A long one shows under "under way", with a Stop.
//
// Plain functions, as `messages.ts`: a message's button is pressed long after the page that said
// it was left. What a gesture taken back changed in the library is given to the window by
// `useTakingBack`, set once by `App.tsx`.

import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import i18n from "i18next";
import type { Book } from "./types";
import { errorMessage } from "./library";
import { say, sayFailed, type SayOptions } from "./messages";
import { doing, over } from "./underWay";

/** What a gesture was (`undo::What`). */
export interface GestureWhat {
  kind:
    | "edit"
    | "editMany"
    | "tagRenamed"
    | "cover"
    | "coverDeleted"
    | "read"
    | "unread"
    | "remove"
    | "shelfOn"
    | "shelfOff"
    | "sent"
    | "converted"
    | "binEmptied"
    | "merge"
    | "attach"
    | "rename"
    | "readings"
    | "columnsBrought"
    | "fieldRemoved"
    | "aside"
    | "notAside"
    | "finished"
    | "rated"
    | "merged";
  count: number;
  name: string;
}

/** The gesture Ctrl+Z would take back (`gesture_last`). */
export interface LastGesture {
  number: number;
  what: GestureWhat;
}

/** What taking a gesture back, or doing it again, did (`gesture_turn`). */
export interface Turned {
  number: number | null;
  what: GestureWhat | null;
  count: number;
  changed: Book[];
  gone: number[];
  shelves: boolean;
  /** The library's own fields changed (one brought back, those calibre's columns made gone). */
  fields?: boolean;
  left: { title: string; error: { code: string; detail: string } }[];
  kept: boolean;
  stopped: boolean;
}

/** What the window does with what a gesture taken back changed. */
export interface TakenBack {
  changed: (books: Book[]) => void;
  dropped: (ids: number[]) => void;
  shelves: () => void;
}

let window_: TakenBack | null = null;
let turning = false;
const turnedWatchers = new Set<(ids: number[]) => void>();

/** The gesture in words: "“Mort” edited", "50 books marked as read". */
export function sayWhat(what: GestureWhat): string {
  const t = i18n.t.bind(i18n);
  const books = t("count.books", { count: what.count });
  const one = what.count === 1 && what.name;
  switch (what.kind) {
    case "edit":
      return t("gesture.edit", { name: what.name });
    case "editMany":
      return one ? t("gesture.edit", { name: what.name }) : t("gesture.editMany", { books });
    case "tagRenamed":
      return t("gesture.tagRenamed", { name: what.name, books });
    case "cover":
      return t("gesture.cover", { name: what.name });
    case "coverDeleted":
      return t("gesture.coverDeleted", { name: what.name });
    case "read":
    case "unread":
    case "remove":
      return one ? t(`gesture.${what.kind}One`, { name: what.name }) : t(`gesture.${what.kind}`, { books });
    case "shelfOn":
    case "shelfOff":
      return t(`gesture.${what.kind}`, { books, name: what.name });
    case "sent":
      return t("gesture.sent", { books });
    case "converted":
      return t("gesture.converted", { name: what.name });
    case "binEmptied":
      return t("gesture.binEmptied");
    case "merge":
      return t("gesture.merge", { name: what.name });
    case "merged":
      return one ? t("gesture.mergedByItselfOne", { name: what.name }) : t("gesture.mergedByItself", { books });
    case "attach":
      return t("gesture.attach", { name: what.name });
    case "readings":
      return t("gesture.readings", { books });
    case "columnsBrought":
      return t("gesture.columns", { books });
    case "fieldRemoved":
      return t("gesture.fieldRemoved", { name: what.name });
    case "aside":
      return t("readingLife.didAside", { name: what.name });
    case "notAside":
      return t("readingLife.didNotAside", { name: what.name });
    case "finished":
      return t("readingLife.didFinished", { name: what.name });
    case "rated":
      return t("readingLife.didRated", { name: what.name });
    case "rename":
      return t("gesture.rename", { folders: t("count.folders", { count: what.count }) });
  }
}

/**
 * Takes back a gesture (`back`: the one numbered, else the newest still done), or does one
 * again (the one numbered, else the last one taken back); then says what was done, what was left alone and why. Nothing when one is
 * being taken back already.
 */
export async function turnGesture(back: boolean, number?: number): Promise<Turned | null> {
  if (turning) return null;
  turning = true;
  const kind = "undoing" as const;
  let total = 0;
  const unlisten = await listen<[number, number]>("gesture-turning", (e) => {
    total = e.payload[1];
    // (one book is taken back at once: no line for it)
    if (total > 1) doing({ kind, back, done: e.payload[0], total }, { run: () => invoke("cancel_gesture_turn"), failed: "gesture.notStopped" });
  });
  try {
    const turned = await invoke<Turned>("gesture_turn", { back, number: number ?? null });
    window_?.changed(turned.changed);
    for (const tell of turnedWatchers) tell(turned.changed.map((b) => b.id));
    window_?.dropped(turned.gone);
    if (turned.shelves) window_?.shelves();
    sayTurned(turned, back);
    return turned;
  } catch (e) {
    sayFailed(i18n.t(back ? "gesture.notUndone" : "gesture.notRedone"), e);
    return null;
  } finally {
    unlisten();
    over(kind);
    turning = false;
  }
}

/** Why a book is left as it is when it changed since the gesture, or left the library (`folder/undo.rs`). */
const CHANGED_SINCE = ["changedSince", "bookNotInLibrary", "cardChanged"];

/** Says what `turnGesture` did. */
function sayTurned(turned: Turned, back: boolean) {
  const t = i18n.t.bind(i18n);
  if (turned.number === null || !turned.what) {
    say(t(back ? "gesture.nothing" : "gesture.nothingAgain"));
    return;
  }
  const what = sayWhat(turned.what);
  if (turned.kept) {
    say(t("gesture.kept", { what }));
    return;
  }
  const number = turned.number;
  // (a field removed and brought back is on no book's line)
  if (turned.count > 0 || turned.fields)
    say(t(back ? "gesture.undone" : "gesture.redone", { what }), {
      next: back ? { label: t("gesture.redo"), run: () => void turnGesture(false, number) } : { label: t("gesture.undo"), run: () => void turnGesture(true, number) },
    });
  if (turned.left.length) {
    const detail = turned.left.map(({ title, error }) => `“${title}” (${errorMessage(error)})`).join("; ");
    // "they changed since" only when that is why: a book the bin would not give back, or any
    // other failure, is said with its own reason under "could not be undone" (session 75d)
    const changed = turned.left.every(({ error }) => CHANGED_SINCE.includes(error.code));
    sayFailed(t(changed ? "gesture.left" : back ? "gesture.notUndone" : "gesture.notRedone"), { code: "booksFailed", detail });
  }
  if (turned.stopped) say(t("gesture.stopped"));
}

/**
 * Says what a gesture did, with "Undo" beside it when the journal noted it (it takes back that
 * gesture, and no other). Asked of the Rust side once the gesture's command answered.
 */
export async function sayDone(text: string, options: SayOptions = {}): Promise<void> {
  let last: LastGesture | null = null;
  try {
    last = await invoke<LastGesture | null>("gesture_last", { back: true });
  } catch {
    // (said without "Undo": Ctrl+Z still finds the gesture)
  }
  const number = last?.number;
  say(text, number === undefined ? options : { ...options, next: { label: i18n.t("gesture.undo"), run: () => void turnGesture(true, number) } });
}

/**
 * Says that the changes two computers made to `count` books were put together without asking
 * (`folder/together.rs`), with "Undo" beside it. The journal says which gesture that was: the user
 * may have made one since, which this "Undo" must not take back.
 */
export async function sayMerged(count: number): Promise<void> {
  let last: LastGesture | null = null;
  try {
    last = await invoke<LastGesture | null>("gesture_last", { back: true });
  } catch {
    // (said without "Undo")
  }
  if (last?.what.kind !== "merged" || last.what.count !== count) return say(sayWhat({ kind: "merged", count, name: "" }));
  const { number, what } = last;
  say(sayWhat(what), { next: { label: i18n.t("gesture.undo"), run: () => void turnGesture(true, number) } });
}

/** Gives the gestures taken back what changes the library shown; set once, by `App.tsx`. */
export function useTakingBack(taken: TakenBack): void {
  useEffect(() => {
    window_ = taken;
    return () => {
      if (window_ === taken) window_ = null;
    };
  }, [taken]);
}

/** Told the numbers of the books each gesture taken back (or done again) changed: a book's page shows its book as it is now. */
export function onTurned(tell: (ids: number[]) => void): () => void {
  turnedWatchers.add(tell);
  return () => {
    turnedWatchers.delete(tell);
  };
}
