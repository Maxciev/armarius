import type { TFunction } from "i18next";
import { invoke } from "@tauri-apps/api/core";
import type { EnhanceStatus } from "../types";
import { fmtBytes } from "../library";
import { confirmFirst } from "../dialogs";
import { enhanceCovers, type EnhanceJob } from "../enhancing";

// (how far the covers are, and their Stop, are with what is being done: `UnderWay.tsx`)

/**
 * Asks for several covers at once. The engine is downloaded first when it is not here, once the
 * user agreed. Says how many covers were put in the line; null when the user said no.
 */
export async function enhanceMany(t: TFunction, jobs: Omit<EnhanceJob, "download">[]): Promise<number | null> {
  if (!jobs.length) return 0;
  const status = await invoke<EnhanceStatus>("book_enhance_status", { id: jobs[0].book });
  if (!status.supported) throw { code: "enhanceUnsupported", detail: "" };
  if (!status.installed && !(await confirmFirst(t("book.enhanceNeedsEngine", { size: fmtBytes(status.downloadBytes) })))) return null;
  return enhanceCovers(
    jobs.map((job) => ({ ...job, download: !status.installed })),
    true,
  );
}
