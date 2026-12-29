// What every page shares beside the library itself: the settings, the e-readers this library knows,
// and the books of a series or of an author (a right-click menu, "Where to buy").

import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import type { Book, Settings } from "./types";
import { seriesInfo } from "./library";
import type { Filters } from "./finding";
import { askIndex } from "./asking";
import type { Order } from "./questions";
import type { Lines } from "./lines";
import { detectBookLanguage } from "./metadata/languages";
import type { BuyContextValue, SeriesBuyInfo } from "./buyContext";
import { dotsByBook, type KnownReader } from "./readers";
import { sayAgain, sayFailed } from "./messages";

/** The settings, read once. */
export function useSettings() {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<Settings | null>(null);
  useEffect(() => {
    invoke<Settings>("get_settings")
      .then(setSettings)
      .catch((e) => sayFailed(t("said.settingsNotRead"), e));
  }, [t]);
  return { settings, setSettings };
}

/** The e-readers this library knows, and what each held when last seen; none without a folder of its own. */
export function useReaders(libraryFolder: string | null) {
  const { t } = useTranslation();
  const [readers, setReaders] = useState<KnownReader[]>([]);
  const loadReaders = useCallback(() => {
    invoke<KnownReader[]>("readers_known")
      .then((known) => {
        setReaders(known);
        sayAgain("readers");
      })
      .catch((e) => sayFailed(t("said.readersNotRead"), e, { once: "readers" }));
  }, [t]);
  const readerDots = useMemo(() => dotsByBook(readers), [readers]);
  // (no folder of one's own, no reader of its own to list)
  if (!libraryFolder && readers.length) setReaders([]);
  useEffect(() => {
    if (!libraryFolder) return;
    loadReaders();
    // (a Kobo synced by itself, docs/NETWORK.md: when it last did is shown)
    const listening = listen("readers-changed", loadReaders);
    return () => void listening.then((unlisten) => unlisten());
  }, [libraryFolder, loadReaders]);
  return { readers, loadReaders, readerDots };
}

/** The books of a series or of an author, asked of the index; and what "Where to buy" needs of a series. */
export function useGroupBooks(lines: Lines, language: string, preferredStore: string | null) {
  /** The books of a series or of an author, in reading order, asked of the index (a menu, "Where to buy"). */
  const booksOfGroup = useCallback(
    async (filters: Filters): Promise<Book[]> => {
      const order: Order = filters.author ? "reading" : "series";
      const asked = await askIndex({ query: "", filters, order, descending: false, relevance: false, language });
      return lines.all(asked.ids);
    },
    [lines, language],
  );
  // For "Where to buy" (Missing books, a series' page): the main authors and the language of a
  // series, asked of the index when its panel opens.
  const seriesBuyInfo = useCallback(
    async (name: string): Promise<SeriesBuyInfo> => {
      const books = await booksOfGroup({ series: name });
      const counts = new Map<string, number>();
      for (const book of books) {
        const language = detectBookLanguage(book).language;
        if (language) counts.set(language, (counts.get(language) ?? 0) + 1);
      }
      const language = [...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
      return { authors: seriesInfo(name, books).authors.slice(0, 2), language };
    },
    [booksOfGroup],
  );
  const buyContext: BuyContextValue = useMemo(() => ({ series: seriesBuyInfo, preferredStore }), [seriesBuyInfo, preferredStore]);
  return { booksOfGroup, buyContext };
}
