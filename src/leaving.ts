// What leaves the window fades: a message, a dialog with its veil, the bar of the books chosen.
// React takes it away at once, so that nothing waits for it; what it was, as it was (what was typed
// in it, how far it was scrolled), is put back for the time of the movement, out of reach of the
// pointer, of the keyboard and of a screen reader. The movement is the stylesheet's (02-base.css,
// "What leaves"). Nothing is put back when the system asks for less movement.

import { useLayoutEffect, type RefObject } from "react";

/** By then it is gone, whether its movement's end was said or not. */
const GONE_MS = 300;

/** Whether what leaves is seen to: not when the system asks for less movement, nor where nothing moves (the tests' page). */
const moves = () => typeof document.body.animate === "function" && !window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const LEAVING = "leaving";

/** Puts `node`, about to be taken away, back where it was until it has faded. */
function fade(node: HTMLElement, one: boolean): void {
  const host = node.parentElement;
  if (!host || !moves()) return;
  const scrolled = [node, ...node.querySelectorAll("*")].filter((e) => e.scrollTop > 0).map((e) => [e, e.scrollTop] as const);
  // (a message is held by its place, which goes down once nothing is said: it leaves in one of its own)
  const place = host.matches(".said-place") ? (host.cloneNode(false) as HTMLElement) : null;
  const page = place ? host.parentElement : host;
  queueMicrotask(() => {
    // (still there: React only set it up again; or another took its place at once)
    if (node.isConnected || !page?.isConnected || (one && page.querySelector(`.${node.classList[0]}`))) return;
    const left = document.createElement("div");
    left.className = LEAVING;
    left.dataset.of = node.classList[0];
    left.inert = true;
    left.setAttribute("aria-hidden", "true");
    // (what says that a dialog is open, or a menu over the page, is no longer true)
    for (const e of [node, ...node.querySelectorAll("[role], [aria-modal], [data-over]")]) for (const name of ["role", "aria-modal", "data-over"]) e.removeAttribute(name);
    if (place) {
      for (const name of ["aria-live", "role"]) place.removeAttribute(name);
      place.append(node);
    }
    left.append(place ?? node);
    page.append(left);
    for (const [e, top] of scrolled) e.scrollTop = top;
    const gone = () => left.remove();
    node.addEventListener("animationend", (e) => e.target === node && gone());
    setTimeout(gone, GONE_MS);
  });
}

/**
 * Fades what `ref` holds when it is taken away. `one`: there is one at a time in its place (a
 * message, the bar), so that the next one has the place to itself at once.
 */
export function useLeaving(ref: RefObject<HTMLElement | null>, one = false) {
  useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    if (one) for (const before of document.querySelectorAll(`.${LEAVING}[data-of="${node.classList[0]}"]`)) before.remove();
    return () => fade(node, one);
  }, [ref, one]);
}
