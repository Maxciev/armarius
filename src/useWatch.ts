// The release watch: the volumes of each series that came out, checked in the background once
// the library is open, or when asked. Results arrive one series at a time while a check runs.

import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { LibraryView, ReleaseStore, WatchEvent } from "./types";
import type { WatchProgress } from "./components/WatchBar";
import { releasesBySeries } from "./releases";
import { sayFailed } from "./messages";
import i18n from "i18next";

export function useWatch(lib: LibraryView | null, fail: (error: unknown) => void) {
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
    invoke<ReleaseStore>("get_releases")
      .then(setReleases)
      .catch((e) => sayFailed(i18n.t("said.releasesNotRead"), e));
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

  // Once the library is open, check the series that are due (in the background).
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the watch of the series starts once the library is there: a job of its own, not drawn state
    if (lib) startWatch(false);
  }, [lib, startWatch]);

  const releasesMap = useMemo(() => releasesBySeries(releases), [releases]);
  const missingCount = useMemo(() => [...releasesMap.values()].reduce((n, s) => n + s.volumes.filter((v) => v.volume.status === "missing" && !v.volume.extra).length, 0), [releasesMap]);

  return { releases, watchRunning, watchProgress, startWatch, releasesMap, missingCount };
}
