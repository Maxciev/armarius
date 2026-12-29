import { useEffect, useRef, type RefObject } from "react";
import { useLatest } from "../latest";
import { wheelZooms } from "../mac";
import { SIZE_MAX, SIZE_MIN, SIZE_STEP, type ReadingLook } from "../reading";
import type { Reader } from "./reader";
import { atEdge } from "./scrolled";
import type { Hear } from "./useEngine";

/** The wheel left alone that long, in milliseconds: what it does next is another gesture. */
const RESTED = 200;

interface Options {
  hear: Hear;
  view: Reader["view"];
  /** What the page is drawn in, with the paper around it. */
  stage: RefObject<HTMLDivElement | null>;
  look: ReadingLook;
  onLook: (look: ReadingLook) => void;
  fixed: boolean;
  /** Its chapters are scrolled: the wheel moves the text, and a click by an edge does nothing. */
  scrolled: boolean;
  /** A panel is open: the wheel moves through it. */
  panel: boolean;
  side: (to: "left" | "right") => void;
  turn: (by: 1 | -1) => void;
  line: (by: 1 | -1, held: boolean) => void;
}

/** The wheel, which turns the page, scrolls the chapter, or makes the letters larger, and a click near an edge of the page. */
export function usePointer({ hear, view, stage, look, onLook, fixed, scrolled, panel, side, turn, line }: Options) {
  const wheeled = useRef(0);
  /**
   * A chapter scrolled: the web view moves it. At its end, the wheel leads to the next one, by
   * another gesture than the one that came there, so that no chapter's end is run past.
   */
  const scrollOn = (e: WheelEvent) => {
    const now = performance.now();
    const rested = now - wheeled.current > RESTED;
    wheeled.current = now;
    if (!view || panel || !e.deltaY || Math.abs(e.deltaY) < Math.abs(e.deltaX)) return;
    const by = e.deltaY > 0 ? 1 : -1;
    // (a book written from top to bottom goes sideways, where the wheel does not)
    if (view.renderer.sideProp === "width" && !atEdge(view.renderer, by)) {
      e.preventDefault();
      line(by, false);
    } else if (rested && atEdge(view.renderer, by)) turn(by);
  };
  const onWheel = (e: WheelEvent) => {
    // Ctrl and the wheel: larger or smaller letters, as a zoom (not for a comic's fixed pages)
    if (wheelZooms(e)) {
      e.preventDefault();
      const now = performance.now();
      if (fixed || Math.abs(e.deltaY) < 1 || now - wheeled.current < 120) return;
      wheeled.current = now;
      const size = Math.min(SIZE_MAX, Math.max(SIZE_MIN, look.size + (e.deltaY < 0 ? SIZE_STEP : -SIZE_STEP)));
      if (size !== look.size) onLook({ ...look, size });
      return;
    }
    // (over a panel beside the page, the wheel moves through that)
    if (e.target instanceof Element && e.target.closest(".reading-panel")) return;
    if (scrolled) return scrollOn(e);
    // (with the contents open, the wheel moves through the contents)
    if (panel || Math.abs(e.deltaY) < Math.abs(e.deltaX) || Math.abs(e.deltaY) < 4) return;
    const now = performance.now();
    if (now - wheeled.current < 260) return;
    wheeled.current = now;
    turn(e.deltaY > 0 ? 1 : -1);
  };
  /** A click near an edge of the page turns it; in the middle, the text is left to the reader. */
  const onPageClick = (e: MouseEvent, doc: Document) => {
    const target = e.target as Element | null;
    const frame = doc.defaultView?.frameElement;
    // (a click a tool took for itself, on a highlight, turns nothing)
    if (scrolled || e.defaultPrevented || !stage.current || !frame || target?.closest?.("a[href]") || !(doc.getSelection()?.isCollapsed ?? true)) return;
    // (the page is not the whole stage when a panel stands beside it)
    const box = (stage.current.querySelector(".reading-page") ?? stage.current).getBoundingClientRect();
    const share = (frame.getBoundingClientRect().left + e.clientX - box.left) / Math.max(1, box.width);
    if (share < 0.25) side("left");
    else if (share > 0.75) side("right");
  };
  const latest = useLatest({ onWheel, onPageClick });
  useEffect(() => {
    // (not passive: Ctrl and the wheel must not zoom the window)
    const wheel = (e: WheelEvent) => latest.current.onWheel(e);
    const element = stage.current;
    element?.addEventListener("wheel", wheel, { passive: false });
    const deaf = hear((doc) => {
      doc.addEventListener("wheel", wheel, { passive: false });
      doc.addEventListener("click", (e) => latest.current.onPageClick(e, doc));
    });
    return () => {
      element?.removeEventListener("wheel", wheel);
      deaf();
    };
  }, [hear, stage, latest]);
}
