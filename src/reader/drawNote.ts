// How a highlight is drawn over the text: its colour behind the words, and a line under them when
// something is written on it. The colours are the paper's (`--note-…`, `12-reading-notes.css`): a paper
// chosen changes them without anything being drawn again.

import type { Note } from "../notes";
import type { Draw } from "../vendor/foliate-js/view.js";

const LINE = 1.5;

/** The lines of a passage: those of its words alone, not the boxes of the paragraphs it holds whole. */
function linesOf(range: Range): DOMRect[] {
  const { commonAncestorContainer: over } = range;
  const doc = over.ownerDocument;
  if (!doc || over.nodeType !== Node.ELEMENT_NODE) return [...range.getClientRects()];
  const lines: DOMRect[] = [];
  const walker = doc.createTreeWalker(over, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_CDATA_SECTION);
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    if (!range.intersectsNode(node) || !node.data.trim()) continue;
    const words = doc.createRange();
    words.setStart(node, node === range.startContainer ? range.startOffset : 0);
    words.setEnd(node, node === range.endContainer ? range.endOffset : node.data.length);
    lines.push(...words.getClientRects());
  }
  return lines;
}

const svg = (name: string) => document.createElementNS("http://www.w3.org/2000/svg", name);

/** What draws a note over its passage (`draw-annotation`): asked again each time the page is laid out. */
export function drawNote({ colour, words }: Pick<Note, "colour" | "words">, range: Range): Draw {
  const doc = range.startContainer.ownerDocument;
  const upright = doc?.defaultView?.getComputedStyle(doc.body).writingMode.startsWith("vertical") ?? false;
  return () => {
    const all = svg("g") as SVGGElement;
    const lines = linesOf(range);
    const boxes = (style: string, at: (line: DOMRect) => [x: number, y: number, width: number, height: number]) => {
      const group = svg("g");
      group.setAttribute("style", style);
      for (const line of lines) {
        const box = svg("rect");
        for (const [n, name] of ["x", "y", "width", "height"].entries()) box.setAttribute(name, String(at(line)[n]));
        group.append(box);
      }
      all.append(group);
    };
    if (colour) boxes(`fill: var(--note-${colour}); opacity: var(--note-strength); mix-blend-mode: var(--note-blend)`, ({ left, top, width, height }) => [left, top, width, height]);
    if (words || !colour) boxes("fill: var(--paper-ink)", ({ left, right, top, bottom, width, height }) => (upright ? [right - LINE, top, LINE, height] : [left, bottom - LINE, width, LINE]));
    return all;
  };
}
