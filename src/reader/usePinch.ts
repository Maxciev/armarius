import { useEffect, useState } from "react";
import { useLatest } from "../latest";
import { SIZE_MAX, SIZE_MIN, SIZE_STEP, TIMES, type BookLook, type ReadingLook } from "../reading";
import type { Reader } from "./reader";

/** The fingers still for that long, in milliseconds: the size reached is the one kept. */
const STILL = 200;
/** Letters made larger lay the whole chapter out again: no more often than that, in milliseconds. */
const LAID_OUT = 120;

interface Options {
  view: Reader["view"];
  fixed: boolean;
  look: ReadingLook;
  onLook: (look: ReadingLook) => void;
  own: BookLook;
  onOwn: (own: BookLook) => void;
}

interface Pinching {
  /** So many times larger than the whole page; or the size of the letters. */
  size: number;
  /** When it was last shown. */
  shown: number;
  /** It is to be shown at the next frame. */
  asked: boolean;
}

/**
 * Two fingers spread on a touchpad: the page, or its letters, follow them. `by` is how many times
 * larger each small turn makes them (`pinched`); `going`: they are not still yet; `stop` lets go of a size not kept yet, for what
 * gives another one.
 */
export function usePinch(options: Options): { going: () => boolean; by: (times: number) => void; stop: () => void } {
  const latest = useLatest(options);
  const [pinch] = useState(() => {
    let now: Pinching | null = null;
    let still: number | undefined;
    /** The page follows the fingers in the engine alone: what is kept of the book is written once they are still. */
    const show = (kept: boolean) => {
      if (!now) return;
      const { view, fixed, look, onLook, own, onOwn } = latest.current;
      const reached = now;
      reached.asked = false;
      if (kept) now = null;
      if (!fixed) {
        if (!kept && performance.now() - reached.shown < LAID_OUT) return;
        reached.shown = performance.now();
        const size = Math.round(reached.size / SIZE_STEP) * SIZE_STEP;
        if (size !== look.size) onLook({ ...look, size });
        return;
      }
      const times = Math.round(reached.size * 100) / 100;
      const fit = times > 1 ? times : undefined;
      // (in the words of `arrange`, in `useEngine.ts`, which then finds nothing to change)
      const zoom = fit ? String(fit) : "fit-page";
      if (view && view.renderer.getAttribute("zoom") !== zoom) view.renderer.setAttribute("zoom", zoom);
      if (kept && fit !== own.fit) onOwn({ ...own, fit });
    };
    return {
      going: () => now !== null,
      by: (times: number) => {
        const { view, fixed, look } = latest.current;
        const [least, most] = fixed ? [1, TIMES[TIMES.length - 1]] : [SIZE_MIN, SIZE_MAX];
        now ??= { size: fixed ? (view?.renderer.times ?? 1) : look.size, shown: 0, asked: false };
        now.size = Math.min(most, Math.max(least, now.size * times));
        window.clearTimeout(still);
        still = window.setTimeout(() => show(true), STILL);
        if (now.asked) return;
        now.asked = true;
        requestAnimationFrame(() => show(false));
      },
      stop: () => {
        window.clearTimeout(still);
        now = null;
      },
    };
  });
  useEffect(() => pinch.stop, [pinch]);
  return pinch;
}
