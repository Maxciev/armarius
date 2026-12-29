// The part of foliate-js (see README.md in this folder) that Armarius uses, typed.

export interface TocItem {
  id?: number;
  label: string;
  href: string;
  subitems?: TocItem[] | null;
}

export interface FoliateBook {
  toc?: TocItem[] | null;
  dir?: string;
  metadata?: { title?: unknown; language?: unknown };
  /** `cfi`: the part's own place in the file, when the format has one. */
  sections: { id?: string | number; cfi?: string; linear?: string; size?: number; createDocument?: () => Promise<Document> }[];
  rendition?: { layout?: string; spread?: string };
  /** EPUB only: every part of the book passes here before it is shown. */
  transformTarget?: EventTarget;
}

/** Where the reader is, as the view says it each time the page changes. */
export interface Relocation {
  /** The part of the book before the end of the page shown, 0 to 1. */
  fraction?: number;
  cfi?: string;
  tocItem?: TocItem | null;
  location?: { current: number; next: number; total: number };
  /** `last`: of two pages shown together (a book of pages), the second. */
  section?: { current: number; last?: number; total: number };
  /** What shows of the page, in one that flows. */
  range?: Range | null;
}

/** What is drawn over the text: the place it covers (a CFI), and whatever else its maker keeps with it. */
export interface Annotation {
  value: string;
  [more: string]: unknown;
}

/** A place found by the engine: the part of the book, and where in its page (once it is laid out). */
export interface Resolved {
  index: number;
  anchor?: (doc: Document) => Range | Element | number;
}

/** What is drawn over a page that flows, each thing by its name. */
export interface Overlayer {
  add(name: string, range: Range, draw: Draw, options?: Record<string, unknown>): void;
  remove(name: string): void;
  /** What covers a point of the page, the last drawn first. */
  hitTest(point: { x: number; y: number }): [name: string, range: Range] | [];
}

/** Draws what covers those boxes (`overlayer.js` has the usual ones: `Overlayer.highlight`, `underline`…). */
export type Draw = (rects: DOMRect[] | DOMRectList, options?: Record<string, unknown>) => SVGElement;

export interface SearchOptions {
  query: string;
  /** One part of the book only; the whole of it when it says nothing. */
  index?: number;
  matchCase?: boolean;
  matchDiacritics?: boolean;
  matchWholeWords?: boolean;
  /** How the places found are marked on the page; an outline when it says nothing. */
  draw?: Draw;
  drawOptions?: Record<string, unknown>;
  /** Which nodes of a page are looked in (a `NodeFilter`'s answer), in place of all but scripts and styles. */
  acceptNode?: (node: Node) => number;
}

export interface Found {
  cfi: string;
  /** Its chapter, as the contents say it: in a search of the whole book. */
  label?: string;
  excerpt: { pre: string; match: string; post: string };
}

/**
 * What a search answers, one after the other: how far it is (the whole book), what a chapter holds
 * (the whole book), a place (one part of the book), and at the end "done".
 */
export type SearchAnswer = { progress: number } | { index: number; label: string; subitems: Found[] } | Found | "done";

/** The text of the page cut into what is said aloud (`tts.js`): each call answers SSML, or nothing at the end. */
export interface Speech {
  doc: Document;
  start(): string | undefined;
  resume(): string | undefined;
  prev(paused?: boolean): string | undefined;
  next(paused?: boolean): string | undefined;
  from(range: Range): string | undefined;
  /** The mark being said: its words are shown (`highlight` of `initTTS`). */
  setMark(mark: string): void;
}

/** What the view says, beside what any element does. */
export interface ViewEvents {
  relocate: CustomEvent<Relocation>;
  /** A page was laid out. */
  load: CustomEvent<{ doc: Document; index: number }>;
  /** A link of the book was followed: `preventDefault` keeps the reader where it is. */
  link: CustomEvent<{ a: HTMLAnchorElement; href: string }>;
  /** A link to a website: `preventDefault` opens nothing. */
  "external-link": CustomEvent<{ a: HTMLAnchorElement; href_: string }>;
  /** A page that flows can be drawn over from now on: what covers it is to be given again (`addAnnotation`). */
  "create-overlay": CustomEvent<{ index: number }>;
  /** An annotation given is to be drawn: `draw` with one of the ways of `overlayer.js`. */
  "draw-annotation": CustomEvent<{ draw: (func: Draw, options?: Record<string, unknown>) => void; annotation: Annotation; doc: Document; range: Range }>;
  /** An annotation was clicked, or shown (`showAnnotation`). */
  "show-annotation": CustomEvent<{ value: string; index: number; range: Range }>;
}

/**
 * The renderer is one of two, whose layout is asked by its attributes: a book that flows
 * (`paginator.js`: `flow`, "paginated" or "scrolled", `gap`, `margin`, `max-inline-size`,
 * `max-column-count`) or a book of pages (`fixed-layout.js`: `spread`, "none", "both" or "auto";
 * `direction`, "ltr" or "rtl"; `zoom`, "fit-page", "fit-width" or how many times larger than fitted
 * to the page).
 */
export type LayoutAttribute = "flow" | "gap" | "margin" | "max-inline-size" | "max-block-size" | "max-column-count" | "animated" | "zoom" | "spread" | "direction";

export interface FoliateRenderer extends HTMLElement {
  setAttribute(name: LayoutAttribute, value: string): void;
  /**
   * How far the page shown goes, in pixels, across the way its chapter is laid out (`sideProp`): it is
   * in the middle of the view, the pages before and after it hidden. A book that flows only.
   */
  size?: number;
  sideProp?: "width" | "height";
  /** Its chapters are scrolled; or, in a book of pages, the page is larger than the view, and is moved in it. */
  scrolled?: boolean;
  /** What is scrolled: the pixels from its top to the top and to the foot of what shows, and its whole height (`vertical-rl`: widths). */
  start?: number;
  end?: number;
  viewSize?: number;
  /** A book of pages: how much larger they are than fitted to the page; and what moves them sideways, false when there is no more on that side. */
  times?: number;
  aside?: (to: "left" | "right") => boolean;
  /** The pages laid out now. `overlayer`: what is drawn over one that flows. */
  getContents: () => { index?: number; doc: Document; overlayer?: Overlayer }[];
  /** A book of pages: the two (or the one) shown together that hold this part of the book. */
  getSpreadOf?: (section: FoliateBook["sections"][number]) => { index: number } | undefined;
  /** Turns to the page that holds this. */
  scrollToAnchor?: (anchor: Range | Element | number, select?: boolean) => Promise<void>;
  /** The part of the book after the one shown, or before it. Nothing while a page is being turned. */
  nextSection?: () => Promise<void>;
  prevSection?: () => Promise<void>;
  setStyles?: (css: string | [string, string]) => void;
  /** The page shown of the chapter (from 1), and the chapter's pages plus two (one blank at each end). */
  page?: number;
  pages?: number;
  next: (distance?: number) => Promise<void>;
  prev: (distance?: number) => Promise<void>;
}

export class View extends HTMLElement {
  book: FoliateBook;
  renderer: FoliateRenderer;
  isFixedLayout: boolean;
  lastLocation: Relocation | null;
  /** The places gone to; "popstate" (its `detail.state`) says the one gone back to. */
  history: EventTarget & { back: () => void; canGoBack: boolean; pushState: (place: string | { fraction: number }) => void };
  open(book: FoliateBook | Blob): Promise<void>;
  close(): void;
  init(options: { lastLocation?: string | null; showTextStart?: boolean }): Promise<void>;
  /** Answers the place gone to; nothing when there is none such (the fault is in the console). */
  goTo(target: string | number | { fraction: number }): Promise<Resolved | undefined>;
  goToFraction(fraction: number): Promise<void>;
  goLeft(): Promise<void>;
  goRight(): Promise<void>;
  /** `distance`: how far a chapter scrolled goes, in pixels; the height of what shows when it says nothing. Past its end, the next chapter. A page larger than the view is moved by so much; without it, it is turned. */
  next(distance?: number): Promise<void>;
  prev(distance?: number): Promise<void>;
  /** The place of a passage of a part of the book, exact in this file alone. */
  getCFI(index: number, range?: Range): string;
  resolveCFI(cfi: string): Resolved;
  /** Where each part of the book begins, 0 to 1, and the end of the last. */
  getSectionFractions(): number[];
  /** The line of the contents a passage is under. */
  getProgressOf(index: number, range?: Range): { tocItem?: TocItem | null };
  /** Has an annotation drawn over its page, if it is laid out ("draw-annotation"); answers where it is. */
  addAnnotation(annotation: Annotation): Promise<{ index: number; label: string } | undefined>;
  deleteAnnotation(annotation: Annotation): Promise<{ index: number; label: string } | undefined>;
  /** Goes to an annotation, and says so ("show-annotation"). */
  showAnnotation(annotation: Annotation): Promise<void>;
  /** Unselects what is selected in the pages. */
  deselect(): void;
  search(options: SearchOptions): AsyncGenerator<SearchAnswer, void, void>;
  /** Forgets the places found, and takes their marks off the page. */
  clearSearch(): void;
  /** Cuts the page shown into what is said aloud, in `tts`. */
  initTTS(granularity?: "word" | "sentence", highlight?: (range: Range) => void): Promise<void>;
  tts: Speech | null;
  addEventListener<K extends keyof ViewEvents>(type: K, listener: (this: View, event: ViewEvents[K]) => unknown, options?: boolean | AddEventListenerOptions): void;
  addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
  removeEventListener<K extends keyof ViewEvents>(type: K, listener: (this: View, event: ViewEvents[K]) => unknown, options?: boolean | EventListenerOptions): void;
  removeEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | EventListenerOptions): void;
}

export function makeBook(file: Blob): Promise<FoliateBook>;
export class UnsupportedTypeError extends Error {}
