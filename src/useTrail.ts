import { useMemo, useRef } from "react";
import { currentStop, previousStop, startTrail, step, visit, type Trail } from "./trail";

/**
 * The pages gone through in this window (see `trail.ts`). `here` gives the page shown as it is
 * now: it is asked each time the page is left, so a page is kept with the place it was left at.
 */
export function useTrail<S>(here: () => S) {
  const trail = useRef<Trail<S> | null>(null);
  const read = useRef(here);
  // eslint-disable-next-line react-hooks/refs -- the latest `here`, read when the page is left: written at each drawing on purpose
  read.current = here;
  return useMemo(() => {
    const get = () => (trail.current ??= startTrail(read.current()));
    return {
      /** Going to a new page. */
      visit(next: S) {
        trail.current = visit(get(), read.current(), next);
      },
      /** Back (-1) or forward (1): the page to show, or null when there is none. */
      step(by: -1 | 1, stillThere?: (stop: S) => boolean): S | null {
        const moved = step(get(), read.current(), by, stillThere);
        if (!moved) return null;
        trail.current = moved;
        return currentStop(moved);
      },
      /** The page one came from, when there is one. */
      previous(): S | undefined {
        return previousStop(get());
      },
      /** Another library: the pages of the one before lead nowhere. */
      restart() {
        trail.current = null;
      },
    };
  }, []);
}
