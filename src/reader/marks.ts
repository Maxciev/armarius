// The places a search found, marked on the page shown. On a page that flows the engine draws over
// the text (its overlay); a page that does not (a PDF, an EPUB of pages) has no overlay, and its
// words are marked by the web view itself (`CSS.highlights`), where it can.

import type { Draw, View } from "../vendor/foliate-js/view.js";

const SVG = "http://www.w3.org/2000/svg";

/** Paints the boxes of a passage in a colour the words show through; and rings them, for the one gone to. */
const painted =
  (colour: string, ring = "none"): Draw =>
  (boxes) => {
    const group = document.createElementNS(SVG, "g");
    for (const [name, value] of Object.entries({ fill: colour, "fill-opacity": 0.32, stroke: ring, "stroke-width": 2 })) group.setAttribute(name, String(value));
    for (const { left, top, width, height } of boxes) {
      const box = document.createElementNS(SVG, "rect");
      for (const [name, value] of Object.entries({ x: left - 1, y: top, width: width + 2, height, rx: 2 })) box.setAttribute(name, String(value));
      group.append(box);
    }
    return group;
  };

const FOUND = "#e0a100";
const SHOWN = "#e2660c";

/** Each place found; the engine draws them, page after page. */
export const drawFound = painted(FOUND);
const drawShown = painted(SHOWN, SHOWN);

/** (the engine takes a click on what is drawn for a click on a note, but on a name of its search) */
const NAME = "foliate-search:shown";

const PAGE_STYLE = `::highlight(armarius-found) { background-color: rgb(224 161 0 / 0.35); } ::highlight(armarius-shown) { background-color: rgb(226 102 12 / 0.55); }`;

type Marking = Window & { CSS?: { highlights?: Map<string, unknown> }; Highlight?: new (...ranges: Range[]) => { priority: number } };

/** The passages of a page at those places; one that is not there (its text not laid out yet) is left out. */
function passages(view: View, doc: Document, index: number, cfis: readonly string[]): Range[] {
  return cfis.flatMap((cfi) => {
    try {
      const at = view.resolveCFI(cfi);
      const range = at.index === index ? at.anchor?.(doc) : null;
      return range && typeof range === "object" && "collapsed" in range && !range.collapsed ? [range] : [];
    } catch {
      return [];
    }
  });
}

/** Moves a page larger than the window so that a passage of it is seen; one that is seen already stays. */
export function bring(moved: HTMLElement, passage: Range, frame: HTMLElement) {
  const page = frame.getBoundingClientRect();
  // (a page drawn smaller or larger than it is: its own measures are not the window's)
  const scale = page.width / frame.offsetWidth || 1;
  const at = passage.getBoundingClientRect();
  const view = moved.getBoundingClientRect();
  const [left, right] = [at.left, at.right].map((x) => page.left + x * scale - view.left);
  const [top, bottom] = [at.top, at.bottom].map((y) => page.top + y * scale - view.top);
  if (left < 0 || right > moved.clientWidth) moved.scrollLeft += (left + right - moved.clientWidth) / 2;
  if (top < 0 || bottom > moved.clientHeight) moved.scrollTop += (top + bottom - moved.clientHeight) / 2;
}

function markPage(view: View, doc: Document, index: number, found: readonly string[], shown: string | null) {
  const page = doc.defaultView as Marking | null;
  if (!page?.CSS?.highlights || !page.Highlight) return;
  if (!doc.getElementById("armarius-marks")) {
    const style = doc.createElement("style");
    style.id = "armarius-marks";
    style.textContent = PAGE_STYLE;
    doc.head.append(style);
  }
  const { highlights } = page.CSS;
  highlights.set("armarius-found", new page.Highlight(...passages(view, doc, index, found)));
  const one = new page.Highlight(...passages(view, doc, index, shown ? [shown] : []));
  one.priority = 1;
  highlights.set("armarius-shown", one);
}

/**
 * Keeps the marks on the pages shown, whichever they become, until what it returns is called: the
 * place gone to (`shown`) apart from the others; and on a page that does not flow, the others too.
 */
export function keepMarks(view: View, found: readonly string[], shown: string | null): () => void {
  const pages = () => view.renderer.getContents();
  let over = false;
  /** The place gone to was brought into view: once, or a page made larger later would jump back to it. */
  let brought = false;
  const mark = () => {
    if (over) return;
    for (const { doc, index, overlayer } of pages()) {
      if (index === undefined || !doc) continue;
      if (view.isFixedLayout) {
        markPage(view, doc, index, found, shown);
        const [range] = brought || !shown ? [] : passages(view, doc, index, [shown]);
        const frame = doc.defaultView?.frameElement;
        if (!range || !frame) continue;
        brought = true;
        if (view.renderer.scrolled) bring(view.renderer, range, frame as HTMLElement);
      } else if (overlayer) {
        const [range] = passages(view, doc, index, shown ? [shown] : []);
        if (range) overlayer.add(NAME, range, drawShown);
        else overlayer.remove(NAME);
      }
    }
  };
  // (the page says it is there just before the engine holds it)
  const soon = () => void Promise.resolve().then(mark);
  const laid = ({ detail: { doc } }: { detail: { doc: Document } }) => {
    doc.addEventListener("text-layer", mark);
    soon();
  };
  for (const { doc } of pages()) doc?.addEventListener("text-layer", mark);
  view.addEventListener("load", laid);
  view.addEventListener("create-overlay", soon);
  mark();
  return () => {
    over = true;
    view.removeEventListener("load", laid);
    view.removeEventListener("create-overlay", soon);
    for (const { doc, overlayer } of pages()) {
      doc?.removeEventListener("text-layer", mark);
      overlayer?.remove(NAME);
      const highlights = (doc?.defaultView as Marking | null)?.CSS?.highlights;
      highlights?.delete("armarius-found");
      highlights?.delete("armarius-shown");
    }
  };
}
