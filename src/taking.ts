// A library taken from another Armarius over the house's network (docs/NETWORK.md, "Another
// Armarius"), the window's side: what a phone does in place of choosing a folder. The books come as
// the Rust side takes them (`taking.rs`), and join the library shown one by one. Like `underWay.ts`,
// a function and not a hook: the page that began it can be left, and it goes on.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import i18n from "i18next";
import { putAway, say, sayFailed } from "./messages";
import { doing, over } from "./underWay";
import type { LibraryView } from "./types";

/** The computer the books come from. */
export interface TakenFrom {
  address: string;
  /** Empty when the computer has no name. */
  name: string;
  /** The shelves chosen; null for the whole library. */
  shelves: string[] | null;
  /** When the books were last taken to the end. */
  last: string | null;
}

export interface TakingState {
  /** False when another library is open here: books are taken into one of their own. */
  possible: boolean;
  from: TakenFrom | null;
  hasPassword: boolean;
  /** Whether the system's secure store keeps the password (a phone has none). */
  keysInVault: boolean;
}

/** What a computer has to give. */
export interface TakingOffer {
  address: string;
  name: string;
  books: number;
  shelves: { id: string; name: string; kind?: string; books: number }[];
}

export interface TakingProgress {
  done: number;
  total: number;
  /** The book on its way, how much of it came, and how much it is (in bytes). */
  title: string;
  came: number;
  size: number;
}

export interface TakingReport {
  taken: number;
  changed: number;
  total: number;
  /** Books taken before and no longer among those chosen: they stay. */
  left: number;
  failed: { title: string; code: string; detail: string }[];
  /** Why it stopped before the end. */
  stopped: { code: string; detail: string } | null;
}

/** What is asked: the password is null for the one saved, the shelves null for the whole library. */
export interface Taking {
  address: string;
  password: string | null;
  shelves: string[] | null;
}

/** Takes the books, `onLibrary` being given the library they come into. Whether it was begun. */
export async function takeBooks(asked: Taking, onLibrary: (view: LibraryView) => void): Promise<boolean> {
  putAway();
  const stop = { run: () => invoke("taking_cancel"), failed: "said.takingNotStopped" };
  doing({ kind: "taking", progress: null }, stop);
  const listening = await Promise.all([
    listen<LibraryView>("taking-view", (e) => onLibrary(e.payload)),
    listen<TakingProgress>("taking-progress", (e) => doing({ kind: "taking", progress: e.payload }, stop)),
  ]);
  try {
    sayTaken(await invoke<TakingReport>("taking_start", { ...asked }));
    return true;
  } catch (e) {
    sayFailed(i18n.t("taking.notBegun"), e);
    return false;
  } finally {
    for (const unlisten of listening) unlisten();
    over("taking");
  }
}

function sayTaken({ taken, changed, left, failed, stopped }: TakingReport) {
  const nf = new Intl.NumberFormat(i18n.language);
  const said = taken || changed ? [i18n.t("taking.done", { taken: nf.format(taken), changed: nf.format(changed) })] : stopped || failed.length ? [] : [i18n.t("taking.upToDate")];
  if (left && !stopped) said.push(i18n.t("taking.left", { n: nf.format(left) }));
  if (stopped?.code === "cancelled") said.push(i18n.t("taking.stopped"));
  if (said.length) say(said.join(" "));
  if (failed.length) {
    const titles = failed.slice(0, 5).map((book) => book.title || "?");
    sayFailed(`${i18n.t("taking.notAll", { n: nf.format(failed.length) })} ${titles.join(", ")}${failed.length > titles.length ? "…" : ""}`, failed[0]);
  }
  if (stopped && stopped.code !== "cancelled") sayFailed(i18n.t("taking.cut"), stopped);
}
