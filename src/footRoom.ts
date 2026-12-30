// The room a page keeps under its last row for what is laid over its foot: the bar of the books
// chosen, a message, what a version brings. Without it the end of a list could not be brought out
// from under them. The page takes it as `--foot-room` (`.content`, `styles/04-controls.css`).

import { useLayoutEffect, type RefObject } from "react";

/** What is laid over the foot of the page, in the page's frame. */
const OVER_THE_FOOT = ":scope > .selection-bar, :scope > .said-place > *";
/** What is left free between the last row and it. */
const CLEAR = 12;

/** How much of the frame's foot is covered, as far up as the highest of `tops` (from the frame's top). */
export function footRoom(height: number, tops: number[]): number {
  const top = Math.min(height, ...tops);
  return top < height ? Math.ceil(height - top) + CLEAR : 0;
}

/**
 * Sets `--foot-room` on the page's frame while something covers its foot. Once it is gone, a page
 * read to its end keeps the room until it is scrolled out of it: taken away at once, the last rows
 * would come down under the pointer.
 */
export function useFootRoom(frame: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const box = frame.current;
    if (!box) return;
    let held = 0;
    const measure = () => {
      // (where they are laid out, not where the movement they come with has them)
      const tops = [...box.querySelectorAll<HTMLElement>(OVER_THE_FOOT)]
        .filter((over) => over.offsetHeight)
        .map((over) => over.offsetTop + (over.offsetParent instanceof HTMLElement && over.offsetParent !== box ? over.offsetParent.offsetTop : 0));
      const room = footRoom(box.offsetHeight, tops);
      if (room < held && [...box.querySelectorAll<HTMLElement>(":scope > .content")].some((page) => page.scrollTop > 0 && page.scrollTop > page.scrollHeight - page.clientHeight - (held - room)))
        return;
      if (room === held) return;
      held = room;
      if (room) box.style.setProperty("--foot-room", `${room}px`);
      else box.style.removeProperty("--foot-room");
    };
    const sizes = new ResizeObserver(measure);
    const follow = () => {
      sizes.disconnect();
      sizes.observe(box);
      for (const over of box.querySelectorAll(OVER_THE_FOOT)) sizes.observe(over);
      measure();
    };
    const came = new MutationObserver(follow);
    came.observe(box, { childList: true });
    // (a message comes and goes in its place, which is raised above the bar: `Messages.tsx`)
    const place = box.querySelector(":scope > .said-place");
    if (place) came.observe(place, { childList: true, attributes: true, attributeFilter: ["style"] });
    const scrolled = () => {
      if (held) measure();
    };
    box.addEventListener("scroll", scrolled, { capture: true, passive: true });
    follow();
    return () => {
      came.disconnect();
      sizes.disconnect();
      box.removeEventListener("scroll", scrolled, { capture: true });
    };
  }, [frame]);
}
