// An EPUB, or an AZW3, made of pages that does not say so: read as the pages it is.
//
// A comic or a picture book turned into one by a program that kept its pages but not the
// word that they are pages (a Kindle comic passed through calibre, say) has, for every document
// of its spine, a page of a fixed size (`<meta name="viewport" content="width=…, height=…">`) with
// a picture for all its content. Its package says nothing of a fixed layout, so a reader takes it
// for text that flows and cuts each picture over several screens. Here such a book is found when
// it opens, and shown as a book of fixed pages: one page a screen, fitted to the window. The file
// is never changed; only the copy read in memory is told what it is.
//
// The rule is strict, so that an illustrated novel is never taken for a comic: one document with
// text in it (a chapter, a title page with words, a table of contents) and the book is read as it
// always was.

/** The most letters a page of pictures may have (a page number, a word drawn in a corner). */
const PAGE_LETTERS = 20;
/** Documents looked at, past which a book is too long to be one of pages: read as it says. */
const MOST_DOCUMENTS = 3000;

/** What a document of the spine is. */
export type DocumentKind =
  /** A page of a fixed size, with pictures for all its content. */
  | "page"
  /** Pictures alone, without a size (a cover put before the pages by a program). */
  | "picture"
  /** Anything else: text, or nothing to see. */
  | "other";

/** The size a document's `viewport` gives, when it gives both its width and its height in pixels. */
export function fixedSize(doc: Document): { width: number; height: number } | null {
  const content = doc.querySelector('meta[name="viewport"]')?.getAttribute("content");
  if (!content) return null;
  const values = new Map(
    content
      .split(/[,;]/)
      .map((part) => part.split("=").map((s) => s.trim().toLowerCase()))
      .filter((pair) => pair.length === 2)
      .map(([key, value]) => [key, value] as const),
  );
  // ("device-width" is the size of the screen: a page that flows)
  const number = (key: string) => {
    const value = values.get(key);
    return value && /^\d+(\.\d+)?(px)?$/.test(value) ? parseFloat(value) : NaN;
  };
  const [width, height] = [number("width"), number("height")];
  return width > 0 && height > 0 ? { width, height } : null;
}

/** What a document of the spine is: a page, a picture without a size, or something else. */
export function documentKind(doc: Document): DocumentKind {
  // an SVG document is a picture with its own size
  if (doc.documentElement?.localName === "svg") return doc.documentElement.getAttribute("viewBox") ? "page" : "picture";
  const body = doc.body ?? doc.querySelector("body");
  if (!body) return "other";
  const pictures = body.querySelectorAll("img, image, svg, picture").length;
  if (pictures === 0 || body.querySelector("video, audio, canvas, iframe, object, embed, form, table")) return "other";
  const letters = (body.textContent ?? "").match(/[\p{L}\p{N}]/gu)?.length ?? 0;
  if (letters > PAGE_LETTERS) return "other";
  return fixedSize(doc) ? "page" : "picture";
}

/**
 * Whether documents of these kinds, in the order of the spine, are a book of pages: at least two
 * pages, nothing but pages and pictures, and most of them pages of a fixed size (a cover or two
 * a program put first, without a size, are allowed).
 */
export function madeOfPages(kinds: DocumentKind[]): boolean {
  const pages = kinds.filter((k) => k === "page").length;
  return pages >= 2 && kinds.every((k) => k !== "other") && pages * 4 >= kinds.length * 3;
}

/** The part of a book (foliate-js) this needs. */
export interface PagedBook {
  rendition?: { layout?: string; spread?: string };
  /** `linear`: a part of an AZW3 that holds nothing says "no", and has no document. */
  sections?: { linear?: string; createDocument?: () => Promise<Document> }[];
}

/**
 * Looks at an EPUB or an AZW3 that does not say it has a fixed layout, document after document, and when it
 * is made of pages tells the copy in memory so (its layout "pre-paginated", one page a screen
 * unless it says how its pages pair). Stops at the first document that is not a page or a
 * picture: a book of text costs the reading of its first document. True when the book is now read
 * as pages.
 */
export async function readAsPages(book: PagedBook): Promise<boolean> {
  const sections = (book.sections ?? []).filter(({ linear, createDocument }) => createDocument || linear !== "no");
  if (book.rendition?.layout === "pre-paginated" || sections.length < 2 || sections.length > MOST_DOCUMENTS) return false;
  const kinds: DocumentKind[] = [];
  for (const section of sections) {
    if (!section.createDocument) return false;
    let kind: DocumentKind;
    try {
      kind = documentKind(await section.createDocument());
    } catch {
      return false;
    }
    if (kind === "other") return false;
    kinds.push(kind);
  }
  if (!madeOfPages(kinds)) return false;
  book.rendition = { ...book.rendition, layout: "pre-paginated", spread: book.rendition?.spread ?? "none" };
  return true;
}
