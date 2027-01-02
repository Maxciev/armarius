import { useEffect, useRef, type RefObject } from "react";
import { useLatest } from "../latest";
import { wheelZooms } from "../mac";
import { ofWindow, pinched } from "../pinch";
import { SIZE_MAX, SIZE_MIN, SIZE_STEP, fitAfter, type BookLook, type ReadingLook } from "../reading";
import type { Reader } from "./reader";
import { atEdge } from "./scrolled";
import type { Hear } from "./useEngine";
import type { Touched } from "./useFinger";
import { usePinch } from "./usePinch";

/** The wheel left alone that long, in milliseconds: what it does next is another gesture. */
const RESTED = 200;

interface Options {
  hear: Hear;
  view: Reader["view"];
  /** What the page is drawn in, with the paper around it. */
  stage: RefObject<HTMLDivElement | null>;
  look: ReadingLook;
  onLook: (look: ReadingLook) => void;
  own: BookLook;
  onOwn: (own: BookLook) => void;
  fixed: boolean;
  /** Its chapters are scrolled: the wheel moves the text, and a click by an edge does nothing. */
  scrolled: boolean;
  /** A panel is open: the wheel moves through it. */
  panel: boolean;
  side: (to: "left" | "right") => void;
  turn: (by: 1 | -1) => void;
  line: (by: 1 | -1, held: boolean) => void;
  /** The touch a click comes from (`useFinger.ts`), null when it is a mouse's; and what a tap in the middle of the page does. */
  finger: () => Touched | null;
  onTap: () => void;
  /** A tap near an edge turned the page. */
  onTurned: () => void;
}

/** The wheel, which turns the page, scrolls the chapter, or makes the letters or the page larger (as two fingers spread on a touchpad do), and a click near an edge of the page; a tap in its middle. */
export function usePointer({ hear, view, stage, look, onLook, own, onOwn, fixed, scrolled, panel, side, turn, line, finger, onTap, onTurned }: Options) {
  const wheeled = useRef(0);
  const pinch = usePinch({ view, fixed, look, onLook, own, onOwn });
  /**
   * A chapter scrolled, or a page larger than the window: the web view moves it. At its end, the
   * wheel leads to the next one, by another gesture than the one that came there, so that no end is
   * run past.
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
    if (ofWindow(e)) return;
    const by = pinched(e, pinch.going());
    if (by) {
      e.preventDefault();
      pinch.by(by);
      // (the fingers let go of, the wheel does not turn the page at once)
      wheeled.current = performance.now();
      return;
    }
    // Ctrl and the wheel: larger or smaller letters, as a zoom; or the page, when it does not flow
    if (wheelZooms(e)) {
      e.preventDefault();
      const now = performance.now();
      if (Math.abs(e.deltaY) < 1 || now - wheeled.current < 120) return;
      wheeled.current = now;
      pinch.stop();
      if (fixed) {
        const fit = fitAfter(view?.renderer.times ?? 1, e.deltaY < 0 ? 1 : -1);
        if (fit !== own.fit) onOwn({ ...own, fit });
        return;
      }
      const size = Math.min(SIZE_MAX, Math.max(SIZE_MIN, look.size + (e.deltaY < 0 ? SIZE_STEP : -SIZE_STEP)));
      if (size !== look.size) onLook({ ...look, size });
      return;
    }
    // (over a panel beside the page, the wheel moves through that)
    if (e.target instanceof Element && e.target.closest(".reading-panel")) return;
    const { start = 0, end = 0, viewSize = 0 } = (fixed && view?.renderer) || {};
    if (scrolled || viewSize - (end - start) > 2) return scrollOn(e);
    // (with the contents open, the wheel moves through the contents)
    if (panel || Math.abs(e.deltaY) < Math.abs(e.deltaX) || Math.abs(e.deltaY) < 4) return;
    const now = performance.now();
    if (now - wheeled.current < 260) return;
    wheeled.current = now;
    turn(e.deltaY > 0 ? 1 : -1);
  };
  /** A click near an edge of the page turns it; in the middle, the text is left to the reader, and a tap is `onTap`. */
  const onPageClick = (e: MouseEvent, doc: Document) => {
    const target = e.target as Element | null;
    const frame = doc.defaultView?.frameElement;
    const touch = finger();
    // (a click a tool took for itself, on a highlight, turns nothing; nor does the tap that lets go of a passage)
    if (e.defaultPrevented || !stage.current || !frame || target?.closest?.("a[href]") || touch?.selected || !(doc.getSelection()?.isCollapsed ?? true)) return;
    if (scrolled) {
      if (touch) onTap();
      return;
    }
    // (the page is not the whole stage when a panel stands beside it)
    const box = (stage.current.querySelector(".reading-page") ?? stage.current).getBoundingClientRect();
    // (the frame of a page that does not flow is drawn larger or smaller than it is)
    const on = frame.getBoundingClientRect();
    const scale = frame instanceof HTMLElement && frame.offsetWidth ? on.width / frame.offsetWidth : 1;
    const share = (on.left + e.clientX * scale - box.left) / Math.max(1, box.width);
    if (share < 0.25) side("left");
    else if (share > 0.75) side("right");
    else {
      if (touch) onTap();
      return;
    }
    if (touch) onTurned();
  };
  /** A tap beside the text, on the paper around it (a comic's page rarely fills a phone): as in the middle. */
  const onStageClick = (e: MouseEvent) => {
    const touch = finger();
    if (touch && !touch.selected && !e.defaultPrevented && (e.target as Element).closest(".reading-page")) onTap();
  };
  const latest = useLatest({ onWheel, onPageClick, onStageClick });
  useEffect(() => {
    // (not passive: Ctrl and the wheel must not zoom the window)
    const wheel = (e: WheelEvent) => latest.current.onWheel(e);
    const element = stage.current;
    const click = (e: MouseEvent) => latest.current.onStageClick(e);
    element?.addEventListener("wheel", wheel, { passive: false });
    element?.addEventListener("click", click);
    const deaf = hear((doc) => {
      doc.addEventListener("wheel", wheel, { passive: false });
      doc.addEventListener("click", (e) => latest.current.onPageClick(e, doc));
    });
    return () => {
      element?.removeEventListener("wheel", wheel);
      element?.removeEventListener("click", click);
      deaf();
    };
  }, [hear, stage, latest]);
}
