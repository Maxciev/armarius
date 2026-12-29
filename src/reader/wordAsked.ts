// The word a passage is, for the dictionary (`Define.tsx`); and the way to its setting.

import { bookLanguageKeys, NO_LANGUAGE } from "../library";
import type { Book } from "../types";
import type { Passage } from "./reader";

/** The tool's name, and what it keeps: the passage being looked up (`Reader.kept`). */
export const DEFINE = "define";

/** What the Rust says of a word (docs/READER.md, "The contract"). */
export interface Definition {
  word: string;
  language: string;
  /** The language the meanings are said in: the book's, or English. */
  saidIn: string;
  kind: string | null;
  meanings: string[];
  /** The address of the page. */
  source: string;
}

/** Chinese, Japanese, Korean, Thai…: words follow each other with no space between them. */
const UNSPACED = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;

/** One to three words; without spaces between them, ten characters. */
export function canBeDefined(text: string): boolean {
  if (!/\p{L}/u.test(text)) return false;
  return text.trim().split(/\s+/).length <= 3 && [...text].length <= (UNSPACED.test(text) ? 10 : 80);
}

const main = (tag: string) => tag.toLowerCase().split(/[-_]/)[0];

/**
 * The language of a passage: what the page says of these words alone (a phrase in Latin); else the
 * book's, as its card says it; else the whole page's; else the window's.
 */
export function languageOf({ range, doc }: Pick<Passage, "range" | "doc">, book: Book, window: string): string {
  const said = (element: Element | null | undefined) => element?.getAttribute("lang") || element?.getAttribute("xml:lang") || "";
  const at = range.startContainer;
  let element = at.nodeType === 1 ? (at as Element) : at.parentElement;
  while (element && element !== doc.body && element !== doc.documentElement && !said(element)) element = element.parentElement;
  const page = said(doc.body) || said(doc.documentElement);
  if (element && element !== doc.body && element !== doc.documentElement) return said(element);
  const [card] = bookLanguageKeys(book).filter((key) => key !== NO_LANGUAGE);
  // (the page may say more than the card: "zh-Hant")
  return card && main(card) !== main(page) ? card : page || window;
}

let goToSetting: () => void = () => {};

/** How the window opens Settings › Sources at the dictionary (`App.tsx`). */
export function whereTheDictionaryIsSet(go: () => void): void {
  goToSetting = go;
}

export const showDictionarySetting = () => goToSetting();
