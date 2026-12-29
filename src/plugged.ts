// The e-readers plugged in, as the library's pages need them: to offer "Send to …" for the books
// chosen and to take books dropped on the reader in the menu's column. Asked of the Rust side when
// it matters (a menu opened, a drag begun) and every few seconds while the bar of the books chosen
// is shown; never all the time, since looking for readers reads the system's disks.

import { useEffect, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { onPhone } from "./phone";
import type { ReaderDevice } from "./types";

/** How often the readers are looked for while a page watches them. */
const EVERY_MS = 5000;

let plugged: readonly ReaderDevice[] = [];
let asking: Promise<readonly ReaderDevice[]> | null = null;
const watchers = new Set<() => void>();

function same(a: readonly ReaderDevice[], b: readonly ReaderDevice[]): boolean {
  return a.length === b.length && a.every((d, i) => d.root === b[i].root && d.name === b[i].name && d.profile === b[i].profile);
}

/** Looks for the readers now; the readers last found while it cannot answer. */
export function askPlugged(): Promise<readonly ReaderDevice[]> {
  // (a phone has none: no cable leads from it to a reader)
  if (onPhone()) return Promise.resolve(plugged);
  asking ??= invoke<ReaderDevice[]>("devices")
    .then((found) => {
      if (!same(found ?? [], plugged)) {
        plugged = found ?? [];
        for (const tell of watchers) tell();
      }
      return plugged;
    })
    // (the reader's page says what fails; here a reader not found is offered nothing)
    .catch(() => plugged)
    .finally(() => {
      asking = null;
    });
  return asking;
}

/**
 * The readers plugged in, waited for no longer than `ms`: what was found last when they take
 * longer to answer (a reader being opened can take seconds).
 */
export function pluggedSoon(ms = 400): Promise<readonly ReaderDevice[]> {
  return Promise.race([askPlugged(), new Promise<readonly ReaderDevice[]>((done) => setTimeout(() => done(plugged), ms))]);
}

/** The readers found last. */
export function pluggedNow(): readonly ReaderDevice[] {
  return plugged;
}

/** Forgets the readers found (for the tests, between two windows drawn). */
export function forgetPlugged(): void {
  plugged = [];
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** The readers plugged in, looked for every few seconds while `looking` (and the window is seen). */
export function usePlugged(looking = false): readonly ReaderDevice[] {
  useEffect(() => {
    if (!looking) return;
    void askPlugged();
    const timer = window.setInterval(() => {
      if (!document.hidden) void askPlugged();
    }, EVERY_MS);
    return () => window.clearInterval(timer);
  }, [looking]);
  return useSyncExternalStore(watch, () => plugged);
}
