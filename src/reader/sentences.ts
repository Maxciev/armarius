/// <reference lib="es2022.intl" />
// A page of the book cut into the sentences said aloud (session RD7 of the audit), each with where
// it stands in the page. What is not read by an eye going along the lines is left out: a call to a
// note, the small characters over Japanese ones, a page's printed number, what the book hides.

export interface Block {
  text: string;
  nodes: Text[];
  /** Where each node begins in the text. */
  starts: number[];
}

/** A sentence: a part of a block's text, white space at its ends left out. */
export interface Sentence {
  block: Block;
  from: number;
  to: number;
}

/** What begins a line of its own, whatever its style says: the first letter of a chapter, floated, does not. */
const BLOCKS = new Set(
  "address article aside blockquote body caption dd details dialog div dl dt fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 header hgroup hr li main nav ol p pre section table tbody td tfoot th thead tr ul".split(
    " ",
  ),
);
const SILENT = new Set("audio canvas head iframe img math noscript object rp rt script style svg template video".split(" "));
const OPS = "http://www.idpf.org/2007/ops";

/** A call to a note: said so by the book, or a number or a sign raised over the line that is a link. */
function noteCall(el: Element, type: string): boolean {
  if (/\bnoteref\b/.test(type) || el.getAttribute("role") === "doc-noteref") return true;
  const raised = el.localName === "sup" ? el.querySelector("a[href]") : el.localName === "a" && el.hasAttribute("href") ? el.querySelector("sup") : null;
  return !!raised && /^[\s[(]*(\p{N}{1,4}|[*†‡§]+|\p{L})[\s\])]*$/u.test(el.textContent ?? "");
}

function silent(el: Element, style: CSSStyleDeclaration | undefined): boolean {
  if (SILENT.has(el.localName) || el.getAttribute("aria-hidden") === "true") return true;
  if (style?.display === "none" || style?.visibility === "hidden") return true;
  const type = el.getAttributeNS(OPS, "type") ?? el.getAttribute("epub:type") ?? "";
  return /\bpagebreak\b/.test(type) || el.getAttribute("role") === "doc-pagebreak" || noteCall(el, type);
}

/** The page's text, line of its own by line of its own. */
function blocksOf(doc: Document): Block[] {
  const blocks: Block[] = [];
  let open: Block = { text: "", nodes: [], starts: [] };
  const close = () => {
    if (/[\p{L}\p{N}]/u.test(open.text)) blocks.push(open);
    open = { text: "", nodes: [], starts: [] };
  };
  const walk = (el: Element) => {
    for (const child of el.childNodes) {
      if (child.nodeType === 3 || child.nodeType === 4) {
        const text = child as Text;
        open.nodes.push(text);
        open.starts.push(open.text.length);
        // (one character for one: a place in the text is a place in the page)
        open.text += text.data.replace(/\s/g, " ");
      } else if (child.nodeType === 1) {
        const inner = child as Element;
        if (inner.localName === "br") {
          close();
          continue;
        }
        const style = doc.defaultView?.getComputedStyle(inner);
        if (silent(inner, style)) continue;
        const floats = !!style?.float && style.float !== "none";
        const apart = BLOCKS.has(inner.localName) || (!floats && /^(block|flex|grid|list-item|table)/.test(style?.display ?? ""));
        if (apart) close();
        walk(inner);
        if (apart) close();
      }
    }
  };
  if (doc.body) walk(doc.body);
  close();
  return blocks;
}

/** "Mr." and the like, and an initial: the sentence goes on after them. */
const SHORTENED = /(?:^|[\s(«“"'’‘])(?:Mr|Mrs|Ms|Dr|St|Ste|Prof|Mme|Mmes|Mlle|MM|Hr|Fr|Sr|Sra|Dott|Sig|Nr|No|vol|pp?|cf|z\. ?B|(?!I\.)\p{Lu})\.\s*$/u;

/** None in an old WebKit: a paragraph is then said whole. */
function segmenter(lang: string): Intl.Segmenter | null {
  if (!Intl.Segmenter) return null;
  try {
    return new Intl.Segmenter(lang, { granularity: "sentence" });
  } catch {
    // (a language written in the book's own way: "en_US")
    return new Intl.Segmenter("en", { granularity: "sentence" });
  }
}

export function sentencesOf(doc: Document, lang: string): Sentence[] {
  const cut = segmenter(lang);
  const sentences: Sentence[] = [];
  for (const block of blocksOf(doc)) {
    let from = 0;
    const add = (to: number) => {
      const said = block.text.slice(from, to);
      // (a line of stars or dashes has nothing to say)
      if (/[\p{L}\p{N}]/u.test(said)) sentences.push({ block, from: from + said.length - said.trimStart().length, to: from + said.trimEnd().length });
      from = to;
    };
    for (const { index, segment } of cut?.segment(block.text) ?? [{ index: 0, segment: block.text }]) {
      const to = index + segment.length;
      // (“Why?” he asked: one sentence)
      const goesOn = SHORTENED.test(block.text.slice(from, to)) || /^\p{Ll}/u.test(block.text.slice(to));
      if (to === block.text.length || !goesOn) add(to);
    }
  }
  return sentences;
}

/** The words of a sentence as the voice is given them: without what only helps to cut a line. */
export const wordsOf = ({ block, from, to }: Sentence) => block.text.slice(from, to).replace(/[\u00ad\u200b]/g, "");

/** Where a place of a block's text is in the page. */
export function placeOf({ nodes, starts }: Block, at: number): { node: Text; offset: number } {
  let i = starts.length - 1;
  while (i > 0 && starts[i] > at) i -= 1;
  return { node: nodes[i], offset: Math.min(at - starts[i], nodes[i].length) };
}

export function rangeOf({ block, from, to }: Sentence): Range {
  const range = block.nodes[0].ownerDocument.createRange();
  const start = placeOf(block, from);
  // (the last character's place, and one more: the end of a node, not the beginning of the next)
  const end = placeOf(block, to - 1);
  range.setStart(start.node, start.offset);
  range.setEnd(end.node, end.offset + 1);
  return range;
}
