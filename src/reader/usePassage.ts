import { useEffect, useState, type RefObject } from "react";
import { useLatest } from "../latest";
import type { Passage, Reader } from "./reader";
import type { Hear } from "./useEngine";

/** How long a selection stays as it is before it is taken for made, in milliseconds. */
const SETTLED = 150;

/** What shows of a passage (or of an element) of a page, in pixels from the corner of the stage; null when none of it does. */
export function boxOf(range: Pick<Range, "getClientRects">, doc: Document, stage: HTMLElement, view: Reader["view"]): Passage["box"] | null {
  const frame = doc.defaultView?.frameElement as HTMLElement | null | undefined;
  if (!frame) return null;
  const at = frame.getBoundingClientRect();
  const on = stage.getBoundingClientRect();
  // (the frame of a page that does not flow is drawn larger or smaller than it is)
  const scale = frame.offsetWidth ? at.width / frame.offsetWidth : 1;
  // a chapter is one long row of pages: a passage that begins or goes on over the page has a part
  // that is in the stage, beside the page shown, and does not show
  // (the view is not the whole stage when a panel stands beside it)
  const of = (view ?? stage).getBoundingClientRect();
  const page = { left: of.left - on.left, top: of.top - on.top, right: of.right - on.left, bottom: of.bottom - on.top };
  const { size, sideProp, scrolled } = view?.renderer ?? {};
  if (size && !scrolled) {
    const [from, to] = sideProp === "height" ? (["top", "bottom"] as const) : (["left", "right"] as const);
    const middle = (page[from] + page[to]) / 2;
    page[from] = Math.max(page[from], middle - size / 2);
    page[to] = Math.min(page[to], middle + size / 2);
  }
  const seen = [...range.getClientRects()]
    .map((r) => ({ left: at.left - on.left + r.left * scale, top: at.top - on.top + r.top * scale, right: at.left - on.left + r.right * scale, bottom: at.top - on.top + r.bottom * scale }))
    .filter((r) => r.right > page.left && r.left < page.right && r.bottom > page.top && r.top < page.bottom);
  if (!seen.length) return null;
  return {
    left: Math.max(page.left, Math.min(...seen.map((r) => r.left))),
    top: Math.max(page.top, Math.min(...seen.map((r) => r.top))),
    right: Math.min(page.right, Math.max(...seen.map((r) => r.right))),
    bottom: Math.min(page.bottom, Math.max(...seen.map((r) => r.bottom))),
  };
}

const withTouch = (passage: Passage | null, touch: boolean): Passage | null => passage && { ...passage, touch };

function passageOf(doc: Document, index: number, stage: HTMLElement | null, view: Reader["view"]): Passage | null {
  const selection = doc.getSelection();
  if (!stage || !selection || selection.isCollapsed || !selection.rangeCount) return null;
  const text = selection.toString().trim();
  const range = selection.getRangeAt(0).cloneRange();
  const box = text ? boxOf(range, doc, stage, view) : null;
  return box && { text, range, doc, index, box };
}

/**
 * The passage selected in a page, once the button is up and the selection still; null when none is,
 * when no tool offers anything for one (`offered`), and once the page is turned. In a chapter
 * scrolled, it is found again where it is once the text is still.
 */
export function usePassage({ hear, view, stage, offered }: { hear: Hear; view: Reader["view"]; stage: RefObject<HTMLElement | null>; offered: boolean }): [Passage | null, () => void] {
  const [passage, setPassage] = useState<Passage | null>(null);
  const latest = useLatest({ offered, view });
  useEffect(() => {
    let over = false;
    const deaf = hear((doc, index) => {
      let down = false;
      let touch = false;
      let settling: number | undefined;
      const changed = () => {
        window.clearTimeout(settling);
        if (!latest.current.offered) return;
        if (doc.getSelection()?.isCollapsed ?? true) setPassage((now) => (now?.doc === doc ? null : now));
        else if (!down) settling = window.setTimeout(() => !over && setPassage(withTouch(passageOf(doc, index, stage.current, latest.current.view), touch)), SETTLED);
      };
      const press = (is: boolean) => (e: PointerEvent) => {
        down = is;
        if (is) touch = e.pointerType === "touch";
        if (!is) changed();
      };
      doc.addEventListener("pointerdown", press(true));
      doc.addEventListener("pointerup", press(false));
      doc.addEventListener("pointercancel", press(false));
      doc.addEventListener("selectionchange", changed);
    });
    return () => {
      over = true;
      deaf();
    };
  }, [hear, stage, latest]);
  useEffect(() => {
    if (!view) return;
    const { renderer } = view;
    const turned = () => {
      const [page] = renderer.scrolled && latest.current.offered ? renderer.getContents() : [];
      setPassage(page ? passageOf(page.doc, page.index ?? 0, stage.current, view) : null);
    };
    const moving = () => renderer.scrolled && setPassage(null);
    view.addEventListener("relocate", turned);
    renderer.addEventListener("scroll", moving);
    return () => {
      view.removeEventListener("relocate", turned);
      renderer.removeEventListener("scroll", moving);
    };
  }, [view, stage, latest]);
  return [offered ? passage : null, () => setPassage(null)];
}
