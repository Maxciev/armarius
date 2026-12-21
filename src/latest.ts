import { useInsertionEffect, useRef, type RefObject } from "react";

/**
 * The latest value given, for what is set up once and called later (a listener, a timer, an answer
 * that comes after): written once the drawing is done and before any other effect runs, so that a
 * drawing React gives up leaves nothing behind. Not to be read while drawing.
 */
export function useLatest<T>(value: T): RefObject<T> {
  const latest = useRef(value);
  useInsertionEffect(() => {
    latest.current = value;
  });
  return latest;
}
