// Narrow and short windows (session 55 of the audit): from 900 by 600, what the pages were drawn
// for, up to 1,280. Under `RAIL_UNDER` pixels wide the menu's column is its icons alone, its names
// under the pointer and for the screen reader, and it opens over the page when asked; whatever
// scrolls in it says so, at the edge where more is.
//
// Under 900 by 600, a tile. A desktop that lays its windows out itself (Hyprland, Sway, niri) gives
// the window any size: half a small screen is some 735 pixels, a third 480, and it can be 300 high
// (`src-tauri/src/desktop.rs`). Everywhere else the user makes the window as small as `SMALLEST`:
// one column of covers. The pages hold there by the stylesheet alone, each rule beside the block
// it changes, in a query of one of the three sizes below, or of the last two together
// (`narrow.test.tsx`): nothing of them is
// read at 900 by 600 and over, where the pages stay as they were drawn.
//
// Under `HAND_UNDER` pixels wide, a phone held upright or a window as narrow (session EV5): the
// column is a bar at the bottom, and opens as a sheet over the page. That, and what a finger needs
// (`useForFinger`), is `src/styles/25-hand.css`.

import { createContext, useContext, useEffect, useLayoutEffect, useState, type RefObject } from "react";
import { onPhone } from "./phone";

/**
 * The smallest the window can be made, its width and its height, where the user sizes it
 * (`minWidth` and `minHeight` of `src-tauri/tauri.conf.json`): the wall is one column of covers,
 * and every page was looked at there and 40 pixels under.
 */
export const SMALLEST = [400, 300] as const;

/** Under this width of the window, the menu's column is its icons alone. */
export const RAIL_UNDER = 1100;

/** Under this width, a tile: narrower than the pages were drawn for. */
export const TILE_UNDER = 900;

/** Under this width, what stood side by side stands one under the other, and the margins narrow. */
export const STACKED_UNDER = 700;

/** Under this width, a window in a hand: the menu is a bar under the page. */
export const HAND_UNDER = 480;

/** Under this height, a low tile: what is laid over the page stays inside it. */
export const LOW_UNDER = 600;

/**
 * Up to this height, a short window: the menu's entries stand closer, and the pages' heads take
 * one row (900 by 600, or 1,280 by 820 with the interface at 130 %, which is 985 by 631).
 */
export const SHORT_UP_TO = 720;

/** True while the window answers `asked`. */
function useAsked(asked: string): boolean {
  const [under, setUnder] = useState(() => typeof window.matchMedia === "function" && window.matchMedia(asked).matches);
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const query = window.matchMedia(asked);
    const changed = () => setUnder(query.matches);
    changed();
    query.addEventListener("change", changed);
    return () => query.removeEventListener("change", changed);
  }, [asked]);
  return under;
}

/** True while the window is narrower than `width`. */
const useUnder = (width: number) => useAsked(`(max-width: ${width - 0.02}px)`);

/** True while the window is narrower than `RAIL_UNDER`. */
export const useRail = () => useUnder(RAIL_UNDER);

/** True while the window is no higher than `SHORT_UP_TO`. */
export const useShort = () => useAsked(`(max-height: ${SHORT_UP_TO}px)`);

/** True while the window is narrower than `HAND_UNDER`. */
export const useHand = () => useUnder(HAND_UNDER);

/** True where the window is used by a finger: as narrow as a hand, or on a phone or a tablet of any width. */
export const useForFinger = () => useHand() || onPhone();

/** Says so on `<html>`, for the stylesheet: `data-finger`, and `data-phone` on a phone or a tablet alone. */
export function useFingerSaid() {
  const finger = useForFinger();
  useLayoutEffect(() => {
    const { dataset } = document.documentElement;
    if (finger) dataset.finger = "";
    else delete dataset.finger;
    if (onPhone()) dataset.phone = "";
    else delete dataset.phone;
  }, [finger]);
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

/** Which sides of a box that scrolls sideways have more beyond them, as the page is read. */
export function moreAcross(box: { scrollLeft: number; scrollWidth: number; clientWidth: number }): string {
  // (read from the right, a box scrolls from 0 down to less than nothing)
  const gone = Math.abs(box.scrollLeft);
  const before = gone > 2;
  const after = gone + box.clientWidth < box.scrollWidth - 2;
  return [before ? "before" : "", after ? "after" : ""].filter(Boolean).join(" ");
}

/** Calls `mark` on the box now, then as it scrolls, changes size, or what it holds does. */
function followBox(box: HTMLElement, mark: () => void): () => void {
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
    return followBox(box, () => {
      const more = moreAt(box);
      if (more) box.dataset.more = more;
      else delete box.dataset.more;
    });
  }, [ref]);
}

/**
 * The same for a box that scrolls sideways, a table wider than the page: `data-across` ("before",
 * "after" or both). `stop`: while it scrolls, the keyboard can stop on it and scroll it with the
 * arrows (WebKit gives no such stop by itself).
 */
export function useMoreAcross(ref: RefObject<HTMLElement | null>, stop = false) {
  useEffect(() => {
    const box = ref.current;
    if (!box) return;
    return followBox(box, () => {
      const more = moreAcross(box);
      if (more) box.dataset.across = more;
      else delete box.dataset.across;
      if (stop && more) box.tabIndex = 0;
      else if (stop) box.removeAttribute("tabindex");
    });
  }, [ref, stop]);
}
