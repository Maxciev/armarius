// The types of `bookGuard.js`, which the library in a browser is given as it is.

/**
 * A style with every address that leaves the book taken out; one that asks nothing is left as it was.
 */
export function cleanStyle(text: string): string;

/** Takes out of a page the elements that are never shown, before a place in it is counted. */
export function dropUnsafe(doc: Document): void;

/** A page of a book with everything that could run code, or ask the network for something, taken out. */
export function cleanMarkup(text: string, type: string): string;

/** Has the engine clean every page of the book and its style sheets, and refuse its script files. */
export function guardBook(book: { transformTarget?: EventTarget }): void;
export function justifyByChoice(text: string): string;
