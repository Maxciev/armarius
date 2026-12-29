// What is being done in the background, in one place: the folder read, books being added, a
// library being taken in, the release watch, a sending to an e-reader, a conversion. Each is shown
// at the bottom of the menu (`components/UnderWay.tsx`), the same on every page, with how far it
// is and, where the Rust side has one, the way to stop it. The covers being enhanced have their
// own line (`enhancing.ts`), which the same place shows beside these.
//
// Like `messages.ts`, plain functions and not a hook: a page that started a sending can be left,
// and the sending is still shown, and ends, where it is shown.

import { useSyncExternalStore } from "react";
import i18n from "i18next";
import type { AdoptProgress, ReadingProgress } from "./types";
import { sayFailed } from "./messages";
import type { TakingProgress } from "./taking";

/** One thing being done, with what the window knows of how far it is. */
export type Work =
  /** The folder read: at the opening after an update (with its steps), or asked by hand (none). */
  | { kind: "reading"; progress: ReadingProgress | null }
  /** The thumbnails made once a library read from scratch is open. */
  | { kind: "thumbnails"; done: number; total: number }
  /** Book files added to the library (`total` 0 while they are looked for). */
  | { kind: "adding"; done: number; total: number }
  /** A folder taken as the library. */
  | { kind: "adopting"; progress: AdoptProgress | null }
  /** Books taken from another Armarius (see `taking.ts`; no progress until the first one). */
  | { kind: "taking"; progress: TakingProgress | null }
  /** The release watch: series checked, and the one being checked. */
  | { kind: "releases"; done: number; total: number; current: string }
  /** Books sent to an e-reader (`refresh`: the copies already there brought up to date). */
  | {
      kind: "sending";
      reader: string;
      refresh: boolean;
      done: number;
      total: number;
      title: string;
      converting: { title: string; to: string; percent: number } | null;
      startedAt: number;
    }
  /** Books sent by mail to a reader's address (beside a sending by the cable, which is another work). */
  | {
      kind: "mailing";
      reader: string;
      done: number;
      total: number;
      title: string;
      converting: { title: string; to: string; percent: number } | null;
      startedAt: number;
    }
  /** A book converted into another format; or several chosen, one after the other (`done` of `total` before the one named). */
  | { kind: "converting"; title: string; to: string; percent: number; done?: number; total?: number }
  /** The same change written into several books chosen (see `editBooks.ts`). */
  | { kind: "editing"; done: number; total: number }
  /** Every folder of the library renamed Author/Title (see `components/RenameFolders.tsx`). */
  | { kind: "renaming"; done: number; total: number }
  /** The BnF asked for the original titles of a file's books (see `components/Readings.tsx`). */
  | { kind: "readings"; done: number; total: number }
  /** The user's shelves at Hardcover asked for; or told what is read here (see `components/ReadingsSend.tsx`). */
  | { kind: "hardcoverShelves" | "hardcoverSend"; done: number; total: number }
  /** The text of the books read for its index (see `textSearch.ts`); its Stop is a pause, taken up again from the page "In the text". */
  | { kind: "text"; done: number; total: number }
  /** A gesture of several books taken back (`back`), or done again (see `undo.ts`). */
  | { kind: "undoing"; back: boolean; done: number; total: number };

export type Kind = Work["kind"];

/** The way to stop a work, where the Rust side has one. */
export interface Stop {
  run: () => Promise<unknown>;
  /** What is said when it could not be stopped (a key of the translations). */
  failed: string;
}

export interface Job {
  work: Work;
  stop?: Stop;
  /** Stop was asked and the work has not ended yet. */
  stopping: boolean;
}

/** In the order they began: one of each kind (the Rust side runs one of each at once). */
let jobs: readonly Job[] = [];
const watchers = new Set<() => void>();

function set(next: readonly Job[]) {
  jobs = next;
  for (const tell of watchers) tell();
}

/** A work began, or is further on: shown, in the place it had. */
export function doing(work: Work, stop?: Stop): void {
  const at = jobs.findIndex((job) => job.work.kind === work.kind);
  if (at < 0) {
    set([...jobs, { work, stop, stopping: false }]);
    return;
  }
  const next = [...jobs];
  next[at] = { work, stop, stopping: jobs[at].stopping };
  set(next);
}

/** A work ended (its outcome is said by whoever started it, in `messages.ts`). */
export function over(kind: Kind): void {
  if (jobs.some((job) => job.work.kind === kind)) set(jobs.filter((job) => job.work.kind !== kind));
}

/** Stops a work, where it can be stopped: it shows "Stopping…" until it ends. */
export function stopJob(kind: Kind): void {
  const job = jobs.find((j) => j.work.kind === kind);
  if (!job?.stop || job.stopping) return;
  const { run, failed } = job.stop;
  set(jobs.map((j) => (j === job ? { ...j, stopping: true } : j)));
  run().catch((e) => {
    set(jobs.map((j) => (j.work.kind === kind ? { ...j, stopping: false } : j)));
    sayFailed(i18n.t(failed), e);
  });
}

/** Whether a work of this kind is under way now. */
export function underWay(kind: Kind): boolean {
  return jobs.some((job) => job.work.kind === kind);
}

/** Forgets every work (for the tests, between two windows drawn). */
export function forgetJobs(): void {
  set([]);
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** What is being done, drawn again each time it changes. */
export function useJobs(): readonly Job[] {
  return useSyncExternalStore(watch, () => jobs);
}
