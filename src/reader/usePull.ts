import { useEffect, type RefObject } from "react";
import { useLatest } from "../latest";
import type { Reader } from "./reader";
import type { Hear } from "./useEngine";

/** How far the mouse goes, in pixels, before it pulls the page: less is a click. */
const PULLED = 4;

const CONTROLS = "a[href], button, input, select, textarea, label, summary, audio, video";
/** What the mouse is for there: a link, a control, words to select. */
const taken = (on: Element) => !!on.closest(CONTROLS) || [...on.childNodes].some((node) => node.nodeType === 3 && !!(node as Text).data.trim());

interface Options {
  hear: Hear;
  view: Reader["view"];
  stage: RefObject<HTMLElement | null>;
}

/**
 * A page larger than the window (a comic's, a PDF's) is pulled by the mouse, its button held. Words
 * are selected all the same: a press on them pulls nothing. Nor does one on the page's own bars. A
 * finger has the web view's own way (`useFinger.ts`).
 */
export function usePull({ hear, view, stage }: Options) {
  const latest = useLatest({ view });
  useEffect(() => {
    /** The press being made: where the mouse was last, and whether it has pulled. */
    let press: { x: number; y: number; pulls: boolean } | null = null;
    /** The press just made pulled the page: its click is not one. */
    let pulled = false;

    /** What is moved, when the page shown is larger than the window. */
    const moved = () => {
      const now = latest.current.view;
      return now?.isFixedLayout && now.renderer.scrolled ? now.renderer : null;
    };
    /** Where the mouse is in the window: the page's frame moves under it as it is pulled. */
    const whereIs = (e: MouseEvent, doc: Document) => {
      const frame = doc === document ? null : (doc.defaultView?.frameElement as HTMLElement | null | undefined);
      if (!frame) return { x: e.clientX, y: e.clientY };
      const on = frame.getBoundingClientRect();
      // (the frame of a page that does not flow is drawn larger or smaller than it is)
      const scale = frame.offsetWidth ? on.width / frame.offsetWidth : 1;
      return { x: on.left + e.clientX * scale, y: on.top + e.clientY * scale };
    };
    const pullable = (e: Event) => !!moved() && !taken(e.target as Element);

    const begin = (e: PointerEvent, doc: Document) => {
      press = null;
      pulled = false;
      // (a press beside a passage selected lets go of it)
      if (e.pointerType !== "mouse" || e.button !== 0 || !pullable(e) || !(doc.getSelection()?.isCollapsed ?? true)) return;
      const at = whereIs(e, doc);
      const page = moved()!;
      const box = page.getBoundingClientRect();
      if (at.x >= box.left + page.clientWidth || at.y >= box.top + page.clientHeight) return;
      press = { ...at, pulls: false };
    };
    const move = (e: PointerEvent, doc: Document) => {
      if (e.pointerType !== "mouse") return;
      const page = moved();
      // (the button was let go of where nothing said so)
      if (press && !(e.buttons & 1)) press = null;
      if (!press || !page) return point(pullable(e) ? "grab" : "", doc);
      const at = whereIs(e, doc);
      if (!press.pulls) {
        if (Math.hypot(at.x - press.x, at.y - press.y) < PULLED) return;
        press.pulls = pulled = true;
        // (from the paper around a page, the mouse goes on over the page, which is another document)
        (e.target as Element).setPointerCapture?.(e.pointerId);
        point("grabbing", doc);
      }
      page.scrollLeft -= at.x - press.x;
      page.scrollTop -= at.y - press.y;
      // (the page stops at its edge, and comes back with the mouse at once)
      press = { ...at, pulls: true };
    };
    const end = (e: PointerEvent, doc: Document) => {
      if (press?.pulls) point(pullable(e) ? "grab" : "", doc);
      press = null;
    };
    /** The hand that says the page can be pulled. */
    const point = (cursor: string, doc: Document) => {
      const on = doc === document ? latest.current.view?.renderer : doc.documentElement;
      if (on?.style && on.style.cursor !== cursor) on.style.cursor = cursor;
    };
    /** The web view would carry the picture away, or select what the mouse goes over. */
    const kept = (e: Event) => press && e.preventDefault();
    const click = (e: Event) => {
      if (pulled) e.preventDefault();
      pulled = false;
    };

    const listen = (on: HTMLElement | Document, doc: Document, mine: (e: Event) => boolean = () => true) => {
      const given = (does: (e: PointerEvent, doc: Document) => void) => (e: Event) => mine(e) && does(e as PointerEvent, doc);
      const all = [
        ["pointerdown", given(begin)],
        ["pointermove", given(move)],
        ["pointerup", given(end)],
        ["pointercancel", given(end)],
        ["dragstart", kept],
        ["selectstart", kept],
      ] as const;
      for (const [name, heard] of all) on.addEventListener(name, heard);
      return () => {
        for (const [name, heard] of all) on.removeEventListener(name, heard);
      };
    };
    // (the paper around the page too; not what is laid over it: a panel, a note, the strips that turn it)
    const element = stage.current;
    const around = element ? listen(element, document, (e) => !!(e.target as Element).closest?.(".reading-page")) : () => {};
    const deaf = hear((doc) => {
      listen(doc, doc);
      // (before whoever turns the page, or opens a note)
      doc.addEventListener("click", click, true);
    });
    return () => {
      around();
      deaf();
    };
  }, [hear, stage, latest]);
}
