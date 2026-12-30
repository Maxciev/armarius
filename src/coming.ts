// A book's page coming in: its cover goes from its place on the wall to its place on the page, and
// the page comes in around it. The movement is the stylesheet's (13-messages.css, "A book's page");
// what is measured for it is here. Nothing waits for it: the page is there, whole, from its first
// frame, and what is in it can be pressed.

/** How long the page under stays seen while the book is read: as long as the stylesheet's `page-held` hides the one that comes. */
export const HELD_MS = 100;
/** By then the movement is over, whether its end was said or not (a window hidden plays nothing). */
const OVER_MS = 500;

/** Where a cover stands in the window. */
export interface Place {
  left: number;
  top: number;
  width: number;
}

/** The page of another book just left, in the same drawing: what is under it was not seen. */
let left: HTMLElement | null = null;

/** Says a book's page goes (`layer`): the one that takes its place, if one does, comes from no cover. */
export function pageGoes(layer: HTMLElement): void {
  left = layer;
  queueMicrotask(() => (left = null));
}

/**
 * The page of book `id` is laid over the wall, and is not read yet: it waits, unseen, and the wall
 * stays. Returns where the book's cover stands there: the one pressed, else the first in sight;
 * null when there is none (opened from a list without covers, or from another book's page; the
 * cover scrolled away; a book without a picture).
 */
export function pageWaits(layer: HTMLElement, id: number): Place | null {
  layer.dataset.comes = "held";
  // (React draws a page twice in development: the page it just left is then this one)
  if (left && left !== layer) return null;
  const box = layer.getBoundingClientRect();
  const wanted = `.cover[data-cover="${id}"]`;
  const pressed = document.activeElement?.closest("main.content .book-card")?.querySelector(wanted);
  for (const cover of [...(pressed ? [pressed] : []), ...document.querySelectorAll(`main.content ${wanted}`)]) {
    if (!cover.querySelector("img")) continue;
    const at = cover.getBoundingClientRect();
    if (at.width && at.right > box.left && at.left < box.right && at.bottom > box.top && at.top < box.bottom) return { left: at.left, top: at.top, width: at.width };
  }
  return null;
}

/** The book is read and its page drawn: it comes in, `from` its cover's place if it has one there. `since`: when it began to wait. */
export function pageComes(layer: HTMLElement, from: Place | null, since: number): void {
  // (it waited so long that it was shown without its book: it is there already)
  if (performance.now() - since > HELD_MS) {
    delete layer.dataset.comes;
    return;
  }
  const cover = from ? layer.querySelector<HTMLElement>(".book-side img.book-big-cover") : null;
  const to = cover?.getBoundingClientRect();
  const over = () => {
    delete layer.dataset.comes;
    delete layer.dataset.fits;
    for (const name of ["--from-x", "--from-y", "--from-size"]) cover?.style.removeProperty(name);
  };
  if (from && cover && to?.width) {
    // (a page that does not scroll does not begin to for a cover that comes from its foot: its bar
    // would push the page aside for as long)
    if (layer.scrollHeight <= layer.clientHeight) layer.dataset.fits = "";
    cover.style.setProperty("--from-x", `${from.left - to.left}px`);
    cover.style.setProperty("--from-y", `${from.top - to.top}px`);
    cover.style.setProperty("--from-size", `${from.width / to.width}`);
    layer.dataset.comes = "cover";
  } else layer.dataset.comes = "page";
  setTimeout(over, OVER_MS);
}
