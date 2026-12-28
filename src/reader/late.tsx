// The parts of the reader's tools that are read late: each a file of its own, that the reader's
// file does not hold.

import { Suspense, lazy, useState } from "react";
import type { ReaderPart } from "./reader";

const loads: (() => Promise<unknown>)[] = [];

/**
 * A part read when it is first drawn, or before (`readPartsAhead`). Once read, it is drawn at
 * once: `lazy` alone shows nothing for a moment even when its file is there, and React may hold
 * that nothing for 300 ms.
 */
export function late(load: () => Promise<{ default: ReaderPart }>): ReaderPart {
  let read: ReaderPart | null = null;
  const loadPart = () =>
    load().then((part) => {
      read = part.default;
      return part;
    });
  const Waited = lazy(loadPart);
  loads.push(loadPart);
  return function Late({ reader }) {
    // (the same from its first drawing to its last: another would forget what it holds)
    const [Part] = useState<ReaderPart>(() => read ?? Waited);
    return (
      <Suspense fallback={null}>
        <Part reader={reader} />
      </Suspense>
    );
  };
}

/** Reads the tools' parts, while the book itself is being read. */
export function readPartsAhead() {
  for (const load of loads)
    load().catch(() => {
      // (asked again when the part is drawn)
    });
}
