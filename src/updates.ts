import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

/** The running version, and whether this build knows where its updates are published. */
export interface AppInfo {
  version: string;
  updates: boolean;
  /** On a phone, which opens no folder: its library is taken from a computer (`taking.ts`). */
  phone?: boolean;
}

export type UpdateState =
  | { phase: "idle" }
  | { phase: "checking" }
  | { phase: "upToDate" }
  | { phase: "available"; version: string; notes: string | null }
  /** `share` is the part downloaded, 0 to 1; null when the size is not known. */
  | { phase: "downloading"; version: string; share: number | null }
  | { phase: "installing"; version: string }
  | { phase: "failed"; step: "check" | "install"; detail: string };

export interface Updates {
  info: AppInfo | null;
  state: UpdateState;
  /** Looks for a new version now (the user asked). */
  look: () => void;
  /** Downloads the version found, installs it and starts Armarius again. */
  install: () => void;
}

function detail(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Looks for a new version when Armarius starts, and installs it when the user says so. Nothing
 * is downloaded before that. A build that does not know where its updates are (a development
 * build) never looks.
 */
export function useUpdates(): Updates {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [state, setState] = useState<UpdateState>({ phase: "idle" });
  const found = useRef<Update | null>(null);

  const search = useCallback(async (asked: boolean) => {
    if (asked) setState({ phase: "checking" });
    try {
      const update = await check({ timeout: 20_000 });
      found.current = update;
      if (update) setState({ phase: "available", version: update.version, notes: update.body?.trim() || null });
      else if (asked) setState({ phase: "upToDate" });
    } catch (e) {
      // at start, no network is not worth a message: the next start looks again
      if (asked) setState({ phase: "failed", step: "check", detail: detail(e) });
    }
  }, []);

  useEffect(() => {
    invoke<AppInfo>("app_info")
      .then((app) => {
        setInfo(app);
        if (app.updates) search(false);
      })
      // (outside the application's window there is no version; inside, the next start asks again)
      .catch(() => {});
  }, [search]);

  const install = useCallback(async () => {
    const update = found.current;
    if (!update) return;
    let total = 0;
    let received = 0;
    setState({ phase: "downloading", version: update.version, share: null });
    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
        } else if (event.event === "Progress") {
          received += event.data.chunkLength;
          setState({ phase: "downloading", version: update.version, share: total ? Math.min(1, received / total) : null });
        } else {
          setState({ phase: "installing", version: update.version });
        }
      });
      await relaunch();
    } catch (e) {
      setState({ phase: "failed", step: "install", detail: detail(e) });
    }
  }, []);

  const look = useCallback(() => {
    search(true);
  }, [search]);

  return { info, state, look, install };
}
