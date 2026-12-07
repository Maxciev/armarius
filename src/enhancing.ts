// Covers enhanced in the background (see `folder/enhance_queue.rs`): the line as every screen
// sees it, and the ways to add to it or stop it. The work goes on whatever screen is shown.

import { useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { EnhanceProgress } from "./types";
import { sayFailed } from "./messages";
import i18n from "i18next";

export interface CoverSize {
  w: number;
  h: number;
}

/** One cover to enhance: the book's own, or a cover found online that becomes the book's first. */
export interface EnhanceJob {
  book: number;
  cover?: unknown;
  /** The batch of "To organize" the book is looked at in. */
  batch?: string;
  /** The user agreed to the engine being downloaded. */
  download: boolean;
}

export interface EnhanceDone {
  book: number;
  before: CoverSize;
  after: CoverSize;
  batch?: string;
}

export interface EnhanceLine {
  running: { book: number; progress?: EnhanceProgress }[];
  waiting: number[];
  done: EnhanceDone[];
  failed: { book: number; error: { code: string; detail: string } }[];
  /** Covers asked for since the line last started from nothing, and how many are over with. */
  asked: number;
  finished: number;
}

const EMPTY: EnhanceLine = { running: [], waiting: [], done: [], failed: [], asked: 0, finished: 0 };

let line: EnhanceLine = EMPTY;
let started = false;
const watchers = new Set<() => void>();

function set(next: EnhanceLine | null | undefined) {
  if (!next) return;
  line = next;
  for (const tell of watchers) tell();
}

function start() {
  if (started) return;
  started = true;
  // (outside the application's window there is nothing to listen to; and the line is sent whole at
  // each change, so one not read now is shown at the next)
  listen<EnhanceLine>("enhance-queue", (e) => set(e.payload)).catch(() => {});
  invoke<EnhanceLine>("enhance_queue")
    .then(set)
    .catch(() => {});
}

function watch(tell: () => void) {
  start();
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** The line, drawn again each time it changes. */
export function useEnhanceLine(): EnhanceLine {
  return useSyncExternalStore(watch, () => line);
}

/** True while covers are being done or wait for their turn. */
export function enhancing(of: EnhanceLine): boolean {
  return of.running.length + of.waiting.length > 0;
}

/**
 * Puts covers in the line and says how many were added. With `onlySmall`, books whose own cover
 * is already large are left out.
 */
export async function enhanceCovers(jobs: EnhanceJob[], onlySmall = false): Promise<number> {
  const before = enhancing(line) ? line.asked : 0;
  const next = await invoke<EnhanceLine>("enhance_add", { jobs, onlySmall });
  set(next);
  return Math.max(0, next.asked - before);
}

/** Stops one book's cover, or the whole line. */
export function stopEnhancing(book?: number) {
  invoke<EnhanceLine>("enhance_cancel", { book: book ?? null })
    .then(set)
    .catch((e) => sayFailed(i18n.t("said.coversNotStopped"), e));
}

/** Forgets what the line did, once it is empty. */
export function forgetEnhanced() {
  invoke<EnhanceLine>("enhance_clear")
    .then(set)
    .catch((e) => sayFailed(i18n.t("said.coversNotPutAway"), e));
}
