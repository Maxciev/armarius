// A chapter scrolled from its beginning to its end (`ReadingLook.flow`): the engine lays it out in
// one piece and leads from one to the next (`paginator.js`, `flow="scrolled"`). Here, how far it is
// and how far a key goes.

import type { FoliateRenderer } from "../vendor/foliate-js/view.js";

/** What an arrow scrolls, in pixels: about three lines. */
export const LINES = 80;
/** What a page key scrolls of the height that shows: the last lines read stay in sight, at the top. */
const SCREEN = 0.88;

/** The chapter's end, or its beginning, shows: going on leads out of it. (The engine leaves up to two pixels.) */
export function atEdge({ start = 0, end = 0, viewSize = 0 }: FoliateRenderer, by: 1 | -1): boolean {
  return by > 0 ? viewSize - end <= 2 : start <= 0;
}

/** How far a page key goes; nothing in a book whose pages are turned. */
export function screenOf({ scrolled, size }: FoliateRenderer): number | undefined {
  return scrolled && size ? size * SCREEN : undefined;
}

/** The chapter counted in heights of the window: the one shown, and how many there are. */
export function screens({ end = 0, size = 0, viewSize = 0 }: FoliateRenderer): [number, number] | undefined {
  if (!size) return undefined;
  const count = (to: number) => Math.max(1, Math.ceil((to - 2) / size));
  const total = count(viewSize);
  return [Math.min(total, count(end)), total];
}
