// A series' page: its books asked of the index, by their numbers, then their lines, all of them
// (the page shows the whole series: its cycles, its gaps).

import { useEffect, useMemo } from "react";
import type { LibraryView } from "./types";
import { seriesInfo } from "./library";
import { useBooksAsked } from "./asking";
import { useLinesOf, type Lines } from "./lines";
import type { LibraryEvents } from "./libraryEvents";

/** No book: what a list that is not shown asks the lines of. */
const NO_IDS: readonly number[] = [];

/** The series shown (`serieName`, null on another page): what its page draws, once its books' lines are all there. */
export function useSeriesPage(serieName: string | null, lib: LibraryView | null, lines: Lines, events: LibraryEvents, language: string) {
  const serieIds = useBooksAsked(serieName !== null, lib, serieName === null ? {} : { series: serieName }, "series", false, language, events);
  const serieLines = useLinesOf(lines, serieIds ?? NO_IDS);
  useEffect(() => {
    if (serieIds?.length) lines.need(serieIds, "serie");
  });
  const current = useMemo(() => {
    if (serieName === null || !serieIds?.length || serieIds.some((id) => !serieLines.has(id))) return undefined;
    return seriesInfo(
      serieName,
      serieIds.map((id) => serieLines.get(id)!),
    );
  }, [serieName, serieIds, serieLines]);
  // a series that has no book (any more): the library's page is shown in its place, as before
  const serieGone = serieIds !== null && serieIds.length === 0;
  return { current, serieGone };
}
