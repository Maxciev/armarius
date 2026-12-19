// Narrow and short windows (session 55 of the audit): from 900 by 600, the smallest allowed, up
// to 1,280. Under `RAIL_UNDER` pixels wide the menu's column is its icons alone, its names under
// the pointer and for the screen reader, and it opens over the page when asked; whatever scrolls
// in it says so, at the edge where more is.

import { createContext, useContext, useEffect, useState, type RefObject } from "react";

/** Under this width of the window, the menu's column is its icons alone. */
export const RAIL_UNDER = 1100;

const RAIL_QUERY = `(max-width: ${RAIL_UNDER - 0.02}px)`;

/** True while the window is narrower than `RAIL_UNDER`. */
export function useRail(): boolean {
  const [rail, setRail] = useState(() => typeof window.matchMedia === "function" && window.matchMedia(RAIL_QUERY).matches);
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const query = window.matchMedia(RAIL_QUERY);
    const changed = () => setRail(query.matches);
    changed();
    query.addEventListener("change", changed);
    return () => query.removeEventListener("change", changed);
  }, []);
  return rail;
}

/** Whether the menu's column is drawn as icons alone (closed: not opened over the page). */
export const RailContext = createContext(false);

/** In the menu's column: true while its names are hidden (the column narrow and not opened). */
export function useInRail(): boolean {
  return useContext(RailContext);
}

/** Which edges of a box that scrolls have more beyond them. */
export function moreAt(box: { scrollTop: number; scrollHeight: number; clientHeight: number }): string {
  // (a pixel or two is the rounding of a screen of 1.25 or 1.5, not more to see)
  const above = box.scrollTop > 2;
  const below = box.scrollTop + box.clientHeight < box.scrollHeight - 2;
  return [above ? "above" : "", below ? "below" : ""].filter(Boolean).join(" ");
}

/**
 * Marks a box that scrolls with `data-more` ("above", "below" or both) while some of what it
 * holds is out of sight there: its stylesheet fades that edge, so that what is scrolled to is
 * seen to be there. Kept as the box scrolls, changes size, or what it holds does.
 */
export function useMoreShown(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const box = ref.current;
    if (!box) return;
    const mark = () => {
      const more = moreAt(box);
      if (more) box.dataset.more = more;
      else delete box.dataset.more;
    };
    mark();
    box.addEventListener("scroll", mark, { passive: true });
    const sizes = new ResizeObserver(mark);
    sizes.observe(box);
    for (const child of box.children) sizes.observe(child);
    const held = new MutationObserver(mark);
    held.observe(box, { childList: true, subtree: true });
    return () => {
      box.removeEventListener("scroll", mark);
      sizes.disconnect();
      held.disconnect();
    };
  }, [ref]);
}
