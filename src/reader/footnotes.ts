// A call to a note, and the note it calls: what in a book's page is one, and what is shown of it
// (`Footnote.tsx`). A book of today says so (`epub:type="noteref"`, `role="doc-noteref"`); an older
// one, or one converted, has a short link ("12", "*") to a paragraph that begins with the same mark.
//
// The note is shown in Armarius's own window, not in the book's frame: nothing of its markup is
// given to the window. It is read as a tree of the tags listed here, with no attribute of theirs but
// a language and a direction, and drawn anew from it. Its styles, its scripts, its addresses stay behind.

import type { FoliateBook, Resolved, View } from "../vendor/foliate-js/view.js";

const OPS = "http://www.idpf.org/2007/ops";

const words = (value: string | null) => (value ?? "").toLowerCase().split(/\s+/).filter(Boolean);
/** What a book says an element is (`epub:type`). */
const typesOf = (el: Element) => words(el.getAttributeNS(OPS, "type") ?? el.getAttribute("epub:type"));
/** What it says it is by its types, or by its roles for a screen reader. */
const saidToBe = (el: Element, types: readonly string[], roles: readonly string[]) =>
  typesOf(el).some((type) => types.includes(type)) || words(el.getAttribute("role")).some((role) => roles.includes(role));

const NOTE_TYPES = ["footnote", "endnote", "rearnote", "note"];
const isNote = (el: Element) => saidToBe(el, NOTE_TYPES, ["doc-footnote", "doc-endnote"]);
const isNotes = (el: Element) => saidToBe(el, ["footnotes", "endnotes", "rearnotes", "notes"], ["doc-endnotes", "doc-footnotes"]);

/** A note at the end of a chapter that `pageStyles` hides from its page: there is nothing to go to. */
export const isHiddenNote = (el: Element) => el.localName.toLowerCase() === "aside" && typesOf(el).some((type) => NOTE_TYPES.includes(type));

// ---------------------------------------------------------------- The call

/** What a link has to look like to be one: what it calls the note by; and whether the book says that it is one. */
export interface Call {
  mark: string;
  said: boolean;
}

/** (NFKC: "¹" is read as "1") */
const plain = (text: string | null) => (text ?? "").normalize("NFKC").replace(/\s+/g, " ").trim();
const SHORT = /^(\d{1,4}\p{L}?|[ivxlcdm]{1,7}|\p{L}|[*†‡§¶#]{1,4})$/iu;

/** ("[12]", "(12)", "Note 12." are 12) */
const markOf = (text: string) =>
  text
    .replace(/^[\s([{]+|[\s)\]}.,:]+$/g, "")
    .replace(/^(notes?|n\.?)\s*(?=\d)/i, "")
    .toLowerCase();

/** The link is a call to a note, or looks like one; null for any other, and for the one that leads back from a note. */
export function callOf(a: Element): Call | null {
  if (saidToBe(a, ["backlink", "referrer"], ["doc-backlink"])) return null;
  const text = plain(a.textContent);
  const mark = markOf(text);
  // (the mark may be all there is above the link: `<sup epub:type="noteref"><a>`)
  const said = [a, a.parentElement].some((el) => el && saidToBe(el, ["noteref"], ["doc-noteref"]));
  return said || SHORT.test(mark) ? { mark, said } : null;
}

// ---------------------------------------------------------------- The note

const BLOCKS = "p, div, li, dd, dt, td, blockquote, section, article, aside";
/** A name a converter gives what holds a note: `fn12`, `_ftn1`, `class="footnote"`, `notes.xhtml`. */
const NAMED = /(foot|end|rear)note|(^|[^a-z])(notes?|fn|ftn|edn)(?![a-z])/i;
/** A paragraph that begins as a numbered one does: it is the next note. */
const NUMBERED = /^[([]?(\d{1,4}\b|[*†‡§¶])/;
/** More than this is no note, but what the book does not say to be one: letters. */
const LONGEST_GUESSED = 4000;
const LONGEST = 30_000;

const textOf = (blocks: readonly Element[]) => plain(blocks.map((el) => el.textContent).join(" "));

/** What holds the note a link leads to: the element said to be one, else the paragraph there and what goes on from it. */
function blocksAt(target: Element): Element[] {
  for (let el: Element | null = target; el; el = el.parentElement) if (isNote(el)) return [el];
  let block = target.closest(BLOCKS);
  // (an anchor with nothing in it, set before the paragraph)
  if (!block || !plain(block.textContent)) {
    let next = (block ?? target).nextElementSibling;
    while (next && !plain(next.textContent)) next = next.nextElementSibling;
    block = next?.closest(BLOCKS) ?? null;
  }
  if (!block) return [];
  const name = block.localName.toLowerCase();
  if (name === "td") return [...(block.parentElement?.children ?? [])];
  const blocks = [block];
  const after = (el: Element) => el.nextElementSibling;
  if (name === "dt") {
    for (let next = after(block); next?.localName.toLowerCase() === "dd"; next = after(next)) blocks.push(next);
  } else if (name === "p") {
    // a second paragraph of the same note is written as the first, and nothing calls it
    for (let next = after(block); next && blocks.length < 8; next = after(next)) {
      if (next.localName !== block.localName || next.getAttribute("class") !== block.getAttribute("class")) break;
      if (next.id || next.querySelector("[id], [name]") || NUMBERED.test(plain(next.textContent))) break;
      blocks.push(next);
    }
  }
  return blocks;
}

/** The names a link, what is in it and what is around it can be led back to by. */
function namesOf(a: Element): Set<string> {
  const near = [a, ...a.querySelectorAll("[id]")];
  for (let el = a.parentElement; el && near.length < 12 && !el.matches(BLOCKS); el = el.parentElement) near.push(el);
  // (its paragraph, or a mark beside it: `<a id="ref1"></a><a href="#n1">1</a>`)
  for (const el of [a.previousElementSibling, a.closest(BLOCKS)]) if (el) near.push(el);
  return new Set(near.flatMap((el) => [el.id, el.getAttribute("name") ?? ""]).filter(Boolean));
}

const fragmentOf = (href: string) => {
  const fragment = href.split("#")[1] ?? "";
  try {
    return decodeURIComponent(fragment);
  } catch {
    return fragment;
  }
};
/** A link of a note that leads back to where it was called from. */
const leadsBack = (link: Element, names: ReadonlySet<string>) => saidToBe(link, ["backlink", "referrer"], ["doc-backlink"]) || names.has(fragmentOf(link.getAttribute("href") ?? ""));

/** The paragraph a short link leads to is a note: numbered with the same mark, in what is said, or named, or linked as notes are. */
function looksLikeNote(target: Element, blocks: readonly Element[], { mark }: Call, names: ReadonlySet<string>, path: string): boolean {
  const text = textOf(blocks);
  if (text.length > LONGEST_GUESSED || blocks.some((el) => el.matches("h1, h2, h3, h4, h5, h6") || el.querySelector("h1, h2, h3, h4"))) return false;
  const around: Element[] = [];
  for (let el: Element | null = target; el; el = el.parentElement) around.push(el);
  if (around.some((el) => isNotes(el) || el.localName.toLowerCase() === "aside")) return true;
  const start = text.replace(/^[([]\s*/, "").toLowerCase();
  const rest = start.slice(mark.length);
  if (!start.startsWith(mark) || rest.replace(/[^\p{L}\p{N}]/gu, "").length < 2) return false;
  // (a letter or a figure alone: "a" is not the first of "and", nor "1" of "1984")
  if (/[\p{L}\p{N}]$/u.test(mark) && /^[\p{L}\p{N}]/u.test(rest)) return false;
  if (/^\p{L}+$/u.test(mark) && !/^\s?[)\].:,]/.test(rest)) return false;
  return (
    NAMED.test(path) ||
    [...around, ...blocks].some((el) => NAMED.test(`${el.id} ${el.getAttribute("class") ?? ""}`)) ||
    blocks.some((el) => [...el.querySelectorAll("a[href]")].some((link) => leadsBack(link, names)))
  );
}

// ---------------------------------------------------------------- What is shown of it

/** A piece of a note as it is drawn: its words, or one of the tags below with what it holds. */
export type Piece = string | Tag;
export interface Tag {
  tag: string;
  lang?: string;
  dir?: string;
  /** A link to another place of the book: its address there. */
  href?: string;
  /** A picture of the page shown, already in the window's hands (`blob:`). */
  src?: string;
  pieces: Piece[];
}

const KEPT = new Set("p div blockquote ul ol li dl dt dd em i strong b sup sub small br span cite q code pre s u table thead tbody tr td th ruby rt rp".split(" "));
/** Tags drawn as another. */
const AS: Record<string, string> = { aside: "div", section: "div", article: "div", h1: "p", h2: "p", h3: "p", h4: "p", h5: "p", h6: "p", tfoot: "tbody" };
const DROPPED = new Set("script style iframe frame frameset object embed applet template noscript form input button select textarea audio video canvas svg head title meta link base".split(" "));
const HOLDS_TAGS = new Set(["ul", "ol", "dl", "table", "thead", "tbody", "tr"]);
/** What stands only inside one of these is a plain block when it is the note itself. */
const INSIDE = new Set(["li", "dt", "dd", "tr", "td", "th"]);
/** Past this many tags one in the other, the words alone. */
const DEEPEST = 40;

interface Reading {
  mark: string;
  names: ReadonlySet<string>;
  /** The address in the book of a link of the note; null for one that leaves the book. */
  resolve: (href: string) => string | null;
}

function piecesOf(node: Node, reading: Reading, depth = 0): Piece[] {
  return [...node.childNodes].flatMap((child): Piece[] => {
    if (child.nodeType === 3 || child.nodeType === 4) return [child.nodeValue ?? ""];
    return child.nodeType === 1 ? pieceOf(child as Element, reading, depth + 1) : [];
  });
}

function pieceOf(el: Element, reading: Reading, depth: number): Piece[] {
  const name = el.localName.toLowerCase();
  if (DROPPED.has(name) || el.hasAttribute("hidden")) return [];
  if (depth > DEEPEST) return [plain(el.textContent)];
  if (name === "img") {
    const src = el.getAttribute("src") ?? "";
    return src.startsWith("blob:") ? [{ tag: "img", src, pieces: [el.getAttribute("alt") ?? ""] }] : [el.getAttribute("alt") ?? ""];
  }
  const pieces = piecesOf(el, reading, depth);
  if (name === "a") {
    const href = el.getAttribute("href");
    if (!href) return pieces;
    // the way back to the text has nothing to do here: an arrow goes; the note's own number stays, as words
    // (a note called twice leads back to its first call, which may be another than this one)
    const text = plain(el.textContent);
    if (text && !/[\p{L}\p{N}*†‡§¶#]/u.test(text)) return [];
    if (leadsBack(el, reading.names) || markOf(text) === reading.mark) return pieces;
    const to = reading.resolve(href);
    return to && text ? [{ tag: "a", href: to, pieces }] : pieces;
  }
  const tag = KEPT.has(name) ? name : AS[name];
  if (!tag) return pieces;
  const lang = el.getAttribute("lang") ?? el.getAttribute("xml:lang") ?? undefined;
  const dir = /^(ltr|rtl)$/i.exec(el.getAttribute("dir") ?? "")?.[0].toLowerCase();
  // (between the lines of a list or of a table, spaces only)
  const held = HOLDS_TAGS.has(tag) ? pieces.filter((piece) => typeof piece !== "string" || piece.trim()) : pieces;
  return [{ tag, ...(lang ? { lang } : {}), ...(dir ? { dir } : {}), pieces: tag === "br" ? [] : held }];
}

export interface Note {
  pieces: Piece[];
  lang?: string;
  dir?: string;
  /** Its page does not show it: there is nothing to go to. */
  hidden: boolean;
}

/** (an element of a page is of its frame's own kind: `instanceof` does not know it) */
const asElement = (found: unknown): Element | null => {
  const node = found && typeof found === "object" ? ("startContainer" in found ? (found as Range).startContainer : "nodeType" in found ? (found as Node) : null) : null;
  return node ? (node.nodeType === 1 ? (node as Element) : node.parentElement) : null;
};

type Resolving = FoliateBook & {
  resolveHref?: (href: string) => Resolved | null | undefined | Promise<Resolved | null | undefined>;
  isExternal?: (href: string) => boolean;
};

/** The note a call of a page leads to; null when what is there is none, or is not found. */
export async function noteOf(view: View, a: Element, href: string, call: Call): Promise<Note | null> {
  const book = view.book as Resolving;
  const at = await book.resolveHref?.(href);
  const section = at ? (book.sections[at.index] as (FoliateBook["sections"][number] & { resolveHref?: (href: string) => string }) | undefined) : undefined;
  if (!at?.anchor || !section) return null;
  // the page shown when the note is in it: its pictures are there
  const doc = view.renderer.getContents().find(({ index }) => index === at.index)?.doc ?? (await section.createDocument?.());
  const target = doc ? asElement(at.anchor(doc)) : null;
  // (the call itself, or what holds it: the link leads to its own page)
  if (!doc || !target || target === doc.body || target === doc.documentElement || target.contains(a)) return null;
  const blocks = blocksAt(target);
  const text = textOf(blocks);
  const names = namesOf(a);
  if (!blocks.length || text.length > LONGEST) return null;
  if (!call.said && !blocks.some(isNote) && !looksLikeNote(target, blocks, call, names, href.split("#")[0])) return null;
  const reading: Reading = {
    mark: call.mark,
    names,
    resolve: (to) => {
      const address = section.resolveHref?.(to) ?? to;
      return /^\s*(javascript|vbscript|data):/i.test(address) || book.isExternal?.(address) ? null : address;
    },
  };
  const pieces = blocks.flatMap((el) => pieceOf(el, reading, 0)).map((piece) => (typeof piece !== "string" && INSIDE.has(piece.tag) ? { ...piece, tag: "div" } : piece));
  if (!hasSomething(pieces)) return null;
  const said = (name: string) => blocks[0].closest(`[${name}]`)?.getAttribute(name) ?? undefined;
  let hidden = false;
  for (let el: Element | null = blocks[0]; el; el = el.parentElement) hidden ||= isHiddenNote(el);
  return { pieces, lang: said("lang") || undefined, dir: /^(ltr|rtl)$/i.exec(said("dir") ?? "")?.[0].toLowerCase(), hidden };
}

const hasSomething = (pieces: readonly Piece[]): boolean => pieces.some((piece) => (typeof piece === "string" ? !!piece.trim() : piece.tag === "img" || hasSomething(piece.pieces)));
