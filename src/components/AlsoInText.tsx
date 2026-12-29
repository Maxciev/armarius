// "Also in the text of 12 books", under the Library's title: how many books hold the words typed
// in the library's search in their text, leading to the page "In the text". Drawn (and read) only
// while the text's index is ready and words worth looking for are typed: see `LibraryPage.tsx`.

import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { tidy, type Filters } from "../finding";
import type { TextAnswer, TextQuestion } from "../textSearch";

/** The library's own answer comes first, and words still being typed are not looked for in every book. */
const AFTER = 400;

export function AlsoInText({ query, filters, onOpen }: { query: string; filters: Filters; onOpen: (words: string) => void }) {
  const { t } = useTranslation();
  const key = JSON.stringify([query, tidy(filters)]);
  const question = useMemo<TextQuestion>(() => {
    const [words, kept] = JSON.parse(key) as [string, Filters];
    return { query: words, filters: kept, cursor: null };
  }, [key]);
  const [found, setFound] = useState<{ key: string; total: number } | null>(null);
  useEffect(() => {
    let wanted = true;
    const timer = window.setTimeout(() => {
      invoke<TextAnswer>("text_find", { question }).then(
        ({ total }) => wanted && setFound({ key, total }),
        // (the library's search is answered all the same: the page "In the text" says what is wrong)
        () => {},
      );
    }, AFTER);
    return () => {
      wanted = false;
      window.clearTimeout(timer);
    };
  }, [key, question]);
  if (found?.key !== key || !found.total) return null;
  return (
    <button type="button" className="link" onClick={() => onOpen(query)}>
      {t("text.also", { count: found.total })}
    </button>
  );
}
