// "What is new": what a version brings, shown once at the first start after an update, and again
// from Settings › About. The lines are the release's own notes, written once in `whatIsNew.json`
// (newest version first, English and the languages someone wrote): `scripts/release.mjs prepare`
// refuses a version that has none there, and `publish` sends the English lines to `latest.json`,
// the banner that offers the update. Nothing is fetched: the file ships in the application, read
// only when there is something to show (a file of its own in the build).

import { useCallback, useEffect, useRef, useState } from "react";

/** Each version's lines, by language: `en` always, the others when someone wrote them. */
export type Notes = Record<string, Record<string, string[]>>;

/** The version that last started on this computer (written at each start, from 0.9.1 on). */
export const SEEN_KEY = "armarius.version.seen";

/** -1, 0 or 1 as version `a` is before, the same as or after `b` ("0.9.10" after "0.9.9"). */
export function compareVersions(a: string, b: string): number {
  const pa = a.split(".").map((n) => parseInt(n, 10) || 0);
  const pb = b.split(".").map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d) return Math.sign(d);
  }
  return 0;
}

/**
 * Whether this start follows an update. `seen` is the version that started last, null when none
 * was ever written: then either Armarius was never opened here (a first installation, which has no
 * library yet: nothing to tell), or the version before was older than 0.9.1, which wrote nothing
 * (it left a library: it is an update).
 */
export function isUpdate(seen: string | null, version: string, hadLibrary: boolean): boolean {
  if (seen === null) return hadLibrary;
  return compareVersions(version, seen) > 0;
}

/** A version's lines in a language: its own, or the English ones until someone writes them. */
export function linesFor(notes: Notes, version: string, language: string): string[] | null {
  const of = notes[version];
  if (!of) return null;
  const base = language.split("-")[0];
  const lines = of[language] ?? of[base] ?? of.en;
  return lines?.length ? lines : null;
}

let loaded: Promise<Notes> | null = null;
/** The notes of every version, read the first time they are needed. */
export function loadNotes(): Promise<Notes> {
  loaded ??= import("./whatIsNew.json").then((m) => m.default as Notes);
  return loaded;
}

function readSeen(): string | null {
  try {
    return localStorage.getItem(SEEN_KEY);
  } catch {
    return null;
  }
}
function writeSeen(version: string) {
  try {
    localStorage.setItem(SEEN_KEY, version);
  } catch {
    // (asked again at the next start)
  }
}

/** A version's lines, in the window's language, once read; null while there are none. */
export function useLines(version: string | null, language: string): string[] | null {
  const [notes, setNotes] = useState<Notes | null>(null);
  useEffect(() => {
    if (!version) return;
    let live = true;
    loadNotes().then(
      (read) => live && setNotes(read),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [version]);
  return version && notes ? linesFor(notes, version, language) : null;
}

/**
 * Whether "What is new" is shown at this start: decided once, when the running version and the
 * library's answer are both known (`library`: "loading" until then), and the version written as
 * seen at once, so that the next start shows nothing whether it was closed or not.
 */
export function useWhatIsNew(version: string | null, library: "loading" | "ready" | "empty"): { shown: boolean; close: () => void } {
  const [shown, setShown] = useState(false);
  const decided = useRef(false);
  useEffect(() => {
    if (decided.current || !version || library === "loading") return;
    decided.current = true;
    const seen = readSeen();
    if (seen !== version) writeSeen(version);
    // (shown once its lines are read, and only if this version has some)
    if (isUpdate(seen, version, library === "ready"))
      loadNotes().then(
        (notes) => setShown(!!notes[version]),
        () => {},
      );
  }, [version, library]);
  const close = useCallback(() => setShown(false), []);
  return { shown, close };
}
