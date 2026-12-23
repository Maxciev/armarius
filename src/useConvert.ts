// "Convert", on a book's page: the formats the book lacks that Armarius can make (EPUB, KEPUB,
// AZW3, and CBZ from a PDF or a CBR), offered in the menu of the file they are made from (session 49 of the
// audit: until then a panel of its own beside the files). The new file is kept in the book's folder
// next to the one it was made from, which is not touched.

import { useEffect, useRef, useState } from "react";
import i18n from "i18next";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookFile } from "./types";
import { say, sayFailed } from "./messages";
import { doing, over } from "./underWay";

/** Formats whose pages are rebuilt into text: the result has to be checked. */
export const PAGE_FORMATS = ["PDF", "DJVU", "CBZ", "CBR"];

/** What is lost in the pages of a PDF drawn as pictures to make a CBZ; nothing when none was. */
export function drawnSaid(pages: number | undefined): string {
  return pages ? i18n.t("convert.drawn", { count: pages, n: new Intl.NumberFormat(i18n.language).format(pages) }) : "";
}

export interface Converting {
  /** [from, to]: what can be made, and from which of the book's files. */
  offers: [string, string][];
  /** A conversion of this book is under way (how far, and its Stop, are with what is being done). */
  running: boolean;
  /** The PDF was found to hold only pictures of pages: the CBZ among the offers is pointed to. */
  pictures: boolean;
  run: (from: string, to: string) => Promise<void>;
}

/**
 * What the book's files can be converted into, and the conversion itself. How far it is, and its
 * Stop, are with what is being done (`underWay.ts`), on every page: the conversion goes on when the
 * book's page is closed, and says how it ended in the list of messages.
 */
export function useConvert(id: number, title: string, files: readonly BookFile[], onDone: () => void): Converting {
  const { t } = useTranslation();
  const [offers, setOffers] = useState<[string, string][]>([]);
  const [running, setRunning] = useState(false);
  const [pictures, setPictures] = useState(false);
  const alive = useRef(true);
  const formats = files.map((f) => f.format).join(",");

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  useEffect(() => {
    invoke<[string, string][]>("convert_offers", { id })
      .then((found) => alive.current && setOffers(found ?? []))
      // (converting is offered when it can be: unasked, it is not offered, and the book is as it was)
      .catch(() => alive.current && setOffers([]));
  }, [id, formats]);

  const run = async (from: string, to: string) => {
    setRunning(true);
    const stop = { run: () => invoke("cancel_convert"), failed: "said.convertNotStopped" };
    doing({ kind: "converting", title, to, percent: 0 }, stop);
    const unlisten = await listen<[number, number]>("book-convert", (e) => {
      if (e.payload[0] === id) doing({ kind: "converting", title, to, percent: e.payload[1] }, stop);
    });
    try {
      const made = await invoke<{ drawnPages: number } | null>("convert_book", { id, from, to });
      say([t("convert.done", { format: to }), drawnSaid(made?.drawnPages)].filter(Boolean).join(" "), { about: title });
      if (alive.current) onDone();
    } catch (e) {
      // (stopped by the user: nothing was made, and nothing failed)
      const code = (e as { code?: string } | null)?.code;
      if (code !== "cancelled") sayFailed(t("said.convertFailed", { format: to }), e, { about: title });
      if (code === "convertPdfNoText" && from === "PDF" && alive.current) setPictures(true);
    } finally {
      unlisten();
      over("converting");
      if (alive.current) setRunning(false);
    }
  };

  return { offers, running, pictures, run };
}
