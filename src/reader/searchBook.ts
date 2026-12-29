// What a search of the book being read answers, and which of its places comes next: the engine
// (`view.search`) goes through the book part by part; what it finds is gathered here for the panel
// (`Search.tsx`), a few hundred places at most.

import { collapse, compare } from "../vendor/foliate-js/epubcfi.js";
import type { Draw, View } from "../vendor/foliate-js/view.js";

/** The most places listed. A word found more often than that is not looked for place by place. */
export const MOST_PLACES = 500;

/** What is looked for: the words, and how. */
export interface Asked {
  words: string;
  /** Not inside a longer word. */
  whole: boolean;
  /** With the same capitals. Accents never count. */
  capitals: boolean;
}

/** A place found. */
export interface Place {
  cfi: string;
  /** The part of the book it is in, as the engine counts them; and its chapter's name, "" for none. */
  index: number;
  chapter: string;
  pre: string;
  match: string;
  post: string;
}

export interface Answer {
  places: Place[];
  /** There were more than `MOST_PLACES`: some are left out. */
  more: boolean;
}

/** Whether a place is on the page shown or after it. A place that is not known has everything after it. */
export function atOrAfter(place: Place, here: string | null | undefined): boolean {
  if (!here) return true;
  try {
    return compare(collapse(here), collapse(place.cfi)) <= 0;
  } catch {
    // (a place no one can read: said to be after, so that something is found)
    return true;
  }
}

/** The places of one chapter, one after the other. A book with no contents has one group a part. */
export interface Chapter {
  name: string;
  index: number;
  /** The number of its first place among them all. */
  first: number;
  places: Place[];
}

export function byChapter(places: readonly Place[]): Chapter[] {
  const chapters: Chapter[] = [];
  places.forEach((place, n) => {
    const last = chapters[chapters.length - 1];
    if (last && last.name === place.chapter && (place.chapter !== "" || last.index === place.index)) last.places.push(place);
    else chapters.push({ name: place.chapter, index: place.index, first: n, places: [place] });
  });
  return chapters;
}

const SKIPPED = ["script", "style", "rt", "rp"];
/** The notes at the end of a chapter that `pageStyles` hides from its page. */
const HIDDEN_NOTE = /(^|\s)(endnote|footnote|note|rearnote)(\s|$)/;

/**
 * What of a page is looked in: its words, without what the page does not show (its scripts, the
 * notes it hides) nor the reading of the characters written over them, which cuts a Japanese word.
 */
export function lookedIn(node: Node): number {
  if (node.nodeType !== Node.ELEMENT_NODE) return NodeFilter.FILTER_ACCEPT;
  const element = node as Element;
  const name = element.localName.toLowerCase();
  if (SKIPPED.includes(name)) return NodeFilter.FILTER_REJECT;
  if (name === "aside" && HIDDEN_NOTE.test(element.getAttributeNS("http://www.idpf.org/2007/ops", "type") ?? element.getAttribute("epub:type") ?? "")) return NodeFilter.FILTER_REJECT;
  return NodeFilter.FILTER_SKIP;
}

/** How long the search may hold the window before it lets it draw, and hear "Stop", in milliseconds. */
const A_TURN = 30;

interface Hears {
  /** Called as it goes: what was found so far, and the part of the book gone through (0 to 1). */
  onProgress: (answer: Answer, progress: number) => void;
  /** The search is to stop: nothing more is said. */
  stopped: () => boolean;
  /**
   * The place the first one is wanted at or after, for a book opened at words: called once, with
   * the first place there, else the last before it.
   */
  lead?: { here: string | null | undefined; to: (place: Place) => void };
}

/** Goes through the book; answers what it found, or null when it was stopped. */
export async function searchBook(view: View, { words, whole, capitals }: Asked, draw: Draw, { onProgress, stopped, lead }: Hears): Promise<Answer | null> {
  let places: Place[] = [];
  let more = false;
  let led = !lead;
  let far = 0;
  let since = performance.now();
  for await (const answer of view.search({ query: words, matchWholeWords: whole, matchCase: capitals, acceptNode: lookedIn, draw })) {
    if (stopped()) return null;
    if (answer === "done") break;
    if ("subitems" in answer) {
      const found = answer.subitems.map(({ cfi, label, excerpt }) => ({ cfi, index: answer.index, chapter: (label ?? answer.label).trim(), ...excerpt, match: excerpt.match.replace(/\s+/g, " ") }));
      const there = led ? undefined : found.find((place) => atOrAfter(place, lead?.here));
      places = [...places, ...found];
      if (places.length > MOST_PLACES) {
        more = true;
        // (looking for the place asked: those just before it are kept, not the book's first)
        const from = led ? 0 : Math.min(places.length - MOST_PLACES, there ? places.indexOf(there) : places.length);
        places = places.slice(from, from + MOST_PLACES);
      }
      if (there) {
        led = true;
        onProgress({ places, more }, far);
        lead?.to(there);
      }
      if (more && led) break;
    } else if ("progress" in answer) {
      far = answer.progress;
      if (performance.now() - since < A_TURN) continue;
      onProgress({ places, more }, far);
      await new Promise((go) => setTimeout(go, 0));
      if (stopped()) return null;
      since = performance.now();
    }
  }
  const last = places[places.length - 1];
  if (!led && last) lead?.to(last);
  return { places, more };
}
