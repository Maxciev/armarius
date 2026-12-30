import { useEffect, useRef, type RefObject } from "react";
import { useLatest } from "../latest";
import type { Reader } from "./reader";
import { atEdge } from "./scrolled";
import type { Hear } from "./useEngine";

/** How far a finger goes, in pixels, before it turns the page; and how much more one way than the other. */
export const SWIPE = 40;
const STRAIGHT = 1.5;
/** How long after a touch, in milliseconds, a click is its own. */
const ITS_CLICK = 700;

export interface Touched {
  /** A passage was selected as the finger came: its tap lets go of it, and does nothing else. */
  selected: boolean;
  at: number;
}

interface Options {
  hear: Hear;
  view: Reader["view"];
  stage: RefObject<HTMLElement | null>;
  /** The page on that side is turned to; the chapter scrolled leads to the one after it, or before it. */
  side: (to: "left" | "right") => void;
  turn: (by: 1 | -1) => void;
  /** A page was turned by the finger. */
  onTurned: () => void;
}

interface Gesture {
  x: number;
  y: number;
  /** What the finger may turn to: no side where a page larger than the window goes on, no chapter before the end of this one. */
  left: boolean;
  right: boolean;
  before: boolean;
  after: boolean;
  /** The web view has nothing to scroll for it. */
  still: boolean;
}

const selectedIn = (doc: Document) => !(doc.getSelection()?.isCollapsed ?? true);

/**
 * A finger drawn across the page turns it, as the button on that side does; up or down, at the end
 * of a chapter scrolled, it leads to the next. A finger that selects a passage turns nothing, nor do
 * two. The page does not follow the finger: it is turned as it is let go (an e-reader's way; the
 * engine's own, which drags the text, is taken out: `vendor/foliate-js/README.md`).
 *
 * Gives the touch a click comes from, for what a tap does (`usePointer.ts`); null when it is a mouse's.
 */
export function useFinger({ hear, view, stage, side, turn, onTurned }: Options): () => Touched | null {
  const touched = useRef<Touched | null>(null);
  const latest = useLatest({ view, side, turn, onTurned });
  useEffect(() => {
    let gesture: Gesture | null = null;
    const begin = (e: TouchEvent, doc: Document) => {
      touched.current = { selected: selectedIn(doc), at: performance.now() };
      const renderer = latest.current.view?.renderer;
      gesture = null;
      if (e.touches.length > 1 || touched.current.selected || !renderer) return;
      const { screenX: x, screenY: y } = e.touches[0];
      const scrolled = !!renderer.scrolled;
      const { scrollLeft, scrollWidth, clientWidth } = renderer;
      // (a page larger than the window: moved by the web view, and turned once its side is reached)
      const wider = scrolled && !!latest.current.view?.isFixedLayout && scrollWidth > clientWidth + 1;
      gesture = {
        x,
        y,
        left: !wider || scrollLeft <= 1,
        right: !wider || scrollLeft + clientWidth >= scrollWidth - 1,
        before: scrolled && atEdge(renderer, -1),
        after: scrolled && atEdge(renderer, 1),
        still: !scrolled,
      };
      // (a chapter scrolled has no page at its side)
      if (scrolled && !latest.current.view?.isFixedLayout) gesture.left = gesture.right = false;
    };
    const move = (e: TouchEvent, doc: Document) => {
      if (gesture && (e.touches.length > 1 || selectedIn(doc))) gesture = null;
      // (the web view would take the finger for itself, to scroll or to go back a page)
      if (gesture?.still && e.cancelable) e.preventDefault();
    };
    const end = (e: TouchEvent, doc: Document) => {
      const was = gesture;
      gesture = null;
      if (touched.current) touched.current.at = performance.now();
      if (!was || e.touches.length || selectedIn(doc)) return;
      const { screenX, screenY } = e.changedTouches[0];
      const [dx, dy] = [screenX - was.x, screenY - was.y];
      const { side, turn, onTurned } = latest.current;
      if (Math.abs(dx) >= SWIPE && Math.abs(dx) > STRAIGHT * Math.abs(dy)) {
        const to = dx < 0 ? "right" : "left";
        if (!was[to]) return;
        side(to);
      } else if (Math.abs(dy) >= SWIPE && Math.abs(dy) > STRAIGHT * Math.abs(dx)) {
        if (!(dy < 0 ? was.after : was.before)) return;
        turn(dy < 0 ? 1 : -1);
      } else return;
      onTurned();
    };
    const cancel = () => (gesture = null);
    const listen = (on: HTMLElement | Document, doc: Document, mine: (e: Event) => boolean = () => true) => {
      const given = (does: (e: TouchEvent, doc: Document) => void) => (e: Event) => mine(e) && does(e as TouchEvent, doc);
      const all = [
        ["touchstart", given(begin)],
        ["touchmove", given(move)],
        ["touchend", given(end)],
        ["touchcancel", cancel],
      ] as const;
      // (not passive: a page that is not scrolled keeps the finger)
      for (const [name, heard] of all) on.addEventListener(name, heard, { passive: false });
      return () => {
        for (const [name, heard] of all) on.removeEventListener(name, heard);
      };
    };
    // (around the page too, a comic's among them; not what is laid over it: a panel, a note)
    const element = stage.current;
    const around = element ? listen(element, document, (e) => e.target === element || !!(e.target as Element).closest(".reading-page, .reading-turn")) : () => {};
    const deaf = hear((doc) => void listen(doc, doc));
    return () => {
      around();
      deaf();
    };
  }, [hear, stage, latest]);
  return () => (touched.current && performance.now() - touched.current.at < ITS_CLICK ? touched.current : null);
}
