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
  sections: { linear?: string; size?: number; createDocument?: () => Promise<Document> }[];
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
  section?: { current: number; total: number };
}

export interface FoliateRenderer extends HTMLElement {
  setStyles?: (css: string | [string, string]) => void;
  /** The page shown of the chapter (from 1), and the chapter's pages plus two (one blank at each end). */
  page?: number;
  pages?: number;
  next: () => Promise<void>;
  prev: () => Promise<void>;
}

export class View extends HTMLElement {
  book: FoliateBook;
  renderer: FoliateRenderer;
  isFixedLayout: boolean;
  lastLocation: Relocation | null;
  history: EventTarget & { back: () => void; canGoBack: boolean };
  open(book: FoliateBook | Blob): Promise<void>;
  close(): void;
  init(options: { lastLocation?: string | null; showTextStart?: boolean }): Promise<void>;
  goTo(target: string | number): Promise<unknown>;
  goToFraction(fraction: number): Promise<void>;
  goLeft(): Promise<void>;
  goRight(): Promise<void>;
  next(): Promise<void>;
  prev(): Promise<void>;
}

export function makeBook(file: Blob): Promise<FoliateBook>;
export class UnsupportedTypeError extends Error {}
