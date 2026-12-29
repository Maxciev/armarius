import { useEffect, useRef } from "react";
import type { Reader } from "./reader";

/** A book opened at words (`readBook(book, { find })`): the search opens with them, once each time they are asked. */
export function SearchAsked({ reader }: { reader: Reader }) {
  const { start, open } = reader;
  const heard = useRef<Reader["start"]>(null);
  useEffect(() => {
    if (!start?.find?.trim() || heard.current === start) return;
    heard.current = start;
    open("search");
  }, [start, open]);
  return null;
}
