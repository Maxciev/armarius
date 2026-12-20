// The sources asked about the books of a batch ("To organize", `sort_collect`), kept outside the
// page (session 57b of the audit). The asking goes on on the Rust side when the page is left for
// the Library: it always did, but what the page knew of it (how far, the time left, the batch at
// the end) was the page's own and went with it. It is kept here instead, for as long as the
// program is open: coming back shows the asking where it is, or the batch it ended with meanwhile.

import { useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ReviewBatch } from "./sorting";

/** The asking under way: the batch's name, the books asked about, how far it is. */
export interface CollectRun {
  name: string;
  ids: number[];
  /** When it started, and when the last book was looked up (for the time left). */
  started: number;
  at: number;
  done: number;
  total: number;
  /** The book that last moved ("" until one has). */
  title: string;
  /** "Stop" was pressed: the books under way finish first. */
  stopping: boolean;
}

/** How the last asking ended, until the page takes it: the batch made, or why there is none. */
export type CollectEnd = { batch: ReviewBatch } | { error: unknown; name: string; ids: number[] };

export interface Collecting {
  run: CollectRun | null;
  ended: CollectEnd | null;
}

let state: Collecting = { run: null, ended: null };
const watchers = new Set<() => void>();

function set(next: Collecting) {
  state = next;
  for (const watcher of watchers) watcher();
}

function watch(watcher: () => void): () => void {
  watchers.add(watcher);
  return () => watchers.delete(watcher);
}

/** The asking as it is now, outside React. */
export function collecting(): Collecting {
  return state;
}

/** The asking as it is now, drawn again at each book looked up and at its end. */
export function useCollecting(): Collecting {
  return useSyncExternalStore(watch, collecting);
}

/** Asks the sources about `ids`; what comes of it is kept here, whichever page is shown. */
export async function startCollect(name: string, ids: number[]): Promise<void> {
  if (state.run) return;
  const now = Date.now();
  set({ run: { name, ids, started: now, at: now, done: 0, total: ids.length, title: "", stopping: false }, ended: null });
  // Several books are asked about at once: the line counts those finished and names the one that
  // last moved ("" when a book has just finished: the name shown stays).
  const unlisten = await listen<[number, number, string]>("sort-collect", (e) => {
    const [done, total, title] = e.payload;
    if (state.run) set({ ...state, run: { ...state.run, done, total, title: title || state.run.title, at: Date.now() } });
  });
  try {
    const batch = await invoke<ReviewBatch>("sort_collect", { name, books: ids });
    set({ run: null, ended: { batch } });
  } catch (error) {
    set({ run: null, ended: { error, name, ids } });
  } finally {
    unlisten();
  }
}

/** "Stop": the books under way finish, the asking then ends as stopped. */
export function stopCollect(): Promise<void> {
  if (!state.run) return Promise.resolve();
  set({ ...state, run: { ...state.run, stopping: true } });
  return invoke<void>("cancel_sort_collect").catch((e: unknown) => {
    if (state.run) set({ ...state, run: { ...state.run, stopping: false } });
    throw e;
  });
}

/** How the last asking ended, taken by the page that shows it (and so forgotten here). */
export function takeEnded(): CollectEnd | null {
  const ended = state.ended;
  if (ended) set({ ...state, ended: null });
  return ended;
}
