// The release watch: the volumes of each series that came out, checked in the background once
// the library is open, or when asked. Results arrive one series at a time while a check runs.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { LibraryView, ReleaseStore, WatchEvent } from "./types";
import type { Listed } from "./questions";
import { askIndex } from "./asking";
import { releasesBySeries } from "./releases";
import { say, sayFailed } from "./messages";
import { doing, over } from "./underWay";
import { useLibraryEvents, type LibraryEvents } from "./libraryEvents";
import i18n from "i18next";

/** How far a check of the series is: shown with what is being done (`UnderWay.tsx`). */
export interface WatchProgress {
  done: number;
  total: number;
  current: string;
}

export function useWatch(lib: LibraryView | null, events: LibraryEvents, fail: (error: unknown) => void) {
  const [releases, setReleases] = useState<ReleaseStore | null>(null);
  const [watchRunning, setWatchRunning] = useState(false);
  const [watchProgress, setWatchProgress] = useState<WatchProgress | null>(null);

  useEffect(() => {
    const unlisten = [
      listen<WatchEvent>("releases", (e) => {
        const event = e.payload;
        if (event.kind === "progress") {
          setWatchRunning(true);
          setWatchProgress({ done: event.done, total: event.total, current: event.current });
        } else if (event.kind === "unit") {
          setReleases((store) => ({ lastRun: store?.lastRun ?? null, units: { ...(store?.units ?? {}), [event.unit.key]: event.unit } }));
        } else {
          setWatchRunning(false);
          setWatchProgress(null);
          const { checked, notFound, errors } = event.summary;
          say(i18n.t("watch.summary", { checked, notFound, errors }), { about: i18n.t("watch.title") });
          invoke<ReleaseStore>("get_releases")
            .then(setReleases)
            .catch((e) => sayFailed(i18n.t("said.releasesNotRead"), e));
        }
      }),
      listen("releases-error", (e) => {
        setWatchRunning(false);
        setWatchProgress(null);
        fail(e.payload);
      }),
    ];
    return () => {
      unlisten.forEach((p) => p.then((f) => f()));
    };
  }, [fail]);

  const startWatch = useCallback(
    async (force: boolean, series?: string[]) => {
      try {
        const started = await invoke<boolean>("check_releases", { force, series: series ?? null });
        if (started) setWatchRunning(true);
      } catch (e) {
        fail(e);
      }
    },
    [fail],
  );

  // In the one place for what is being done, with its Stop.
  useEffect(() => {
    if (watchRunning)
      doing(
        { kind: "releases", done: watchProgress?.done ?? 0, total: watchProgress?.total ?? 0, current: watchProgress?.current ?? "" },
        { run: () => invoke("cancel_releases"), failed: "said.releasesNotStopped" },
      );
    else over("releases");
  }, [watchRunning, watchProgress]);
  useEffect(() => () => over("releases"), []);

  // Once the library is open: the results of the last checks, then the series that are due are
  // checked, in the background, through the same reading of the library (kept on the Rust side
  // from the one to the other: `thenCheck`). Checked again for another library, and when a series
  // comes (books added, a book put in a series the library did not have), which is due at once;
  // not at each other change of the books (a thumbnail made, a book marked read), as each check
  // reads the whole library.
  const folder = lib?.folder ?? null;
  const [seriesCame, setSeriesCame] = useState(0);
  // how many series the library had when it was last read whole
  const seriesKnown = useRef<number | null>(null);
  useLibraryEvents(events, (event) => {
    if (event.kind === "gone") return;
    if (event.kind === "whole") {
      // (the library read again: more series than before, one came)
      const question = { query: "", order: "name", language: i18n.language, from: 0, count: 0 };
      invoke<Listed<unknown>>("library_series", { question }).then(
        ({ total }) => {
          if (seriesKnown.current !== null && total > seriesKnown.current) setSeriesCame((n) => n + 1);
          seriesKnown.current = total;
        },
        () => {},
      );
      return;
    }
    // a book put in a series: a series that came when the library has no other book of it
    const named = new Map<string, Set<number>>();
    for (const { was, now } of event.changes) {
      if (!now.series || now.series === was?.series) continue;
      if (!named.has(now.series)) named.set(now.series, new Set());
      named.get(now.series)!.add(now.id);
    }
    for (const [name, ids] of named)
      askIndex({ query: "", filters: { series: name }, order: "added", descending: false, relevance: false }).then(
        (asked) => {
          if (!asked.ids.every((id) => ids.has(id))) return;
          if (seriesKnown.current !== null) seriesKnown.current += 1;
          setSeriesCame((n) => n + 1);
        },
        () => {},
      );
  });
  const resultsAsked = useRef(false);
  useEffect(() => {
    if (!folder) return;
    if (resultsAsked.current) {
      void startWatch(false);
      return;
    }
    resultsAsked.current = true;
    // (the books read for the results are kept for the check started next: one reading for both)
    invoke<ReleaseStore>("get_releases", { thenCheck: true })
      .then(setReleases, (e) => sayFailed(i18n.t("said.releasesNotRead"), e))
      // (after: the check keeps its own reading for the results asked once it is over)
      .finally(() => void startWatch(false));
  }, [folder, seriesCame, startWatch]);

  const releasesMap = useMemo(() => releasesBySeries(releases), [releases]);
  const missingCount = useMemo(() => [...releasesMap.values()].reduce((n, s) => n + s.volumes.filter((v) => v.volume.status === "missing" && !v.volume.extra).length, 0), [releasesMap]);

  return { releases, watchRunning, watchProgress, startWatch, releasesMap, missingCount };
}
