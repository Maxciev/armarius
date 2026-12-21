// What a theme's dress writes over the line of a page's title (`styles/21-neon.css`): the version of
// Armarius that runs and the day, "V0.9 // 21-12-2026", the day's parts in the order of the language
// shown. Kept as a value on <html>, `--stamp`, for the stylesheet to draw.

import { invoke } from "@tauri-apps/api/core";
import i18n from "./i18n";

/** A version as it is said: without the zero of a first number of three. */
export const shortVersion = (version: string) => `V${version.replace(/^(\d+\.\d+)\.0$/, "$1")}`;

/** The day in figures, dashes between them, in the language's order. */
export function dayInFigures(day: Date, language: string): string {
  const parts = new Intl.DateTimeFormat(language, { day: "2-digit", month: "2-digit", year: "numeric", numberingSystem: "latn", calendar: "gregory" }).formatToParts(day);
  return parts.flatMap(({ type, value }) => (type === "day" || type === "month" || type === "year" ? [value] : [])).join("-");
}

let version: string | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
let begun = false;

function write() {
  const now = new Date();
  const said = [version && shortVersion(version), dayInFigures(now, i18n.language)].filter(Boolean).join(" // ");
  document.documentElement.style.setProperty("--stamp", JSON.stringify(said));
  // (written again at midnight)
  clearTimeout(timer);
  timer = setTimeout(write, new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime() - now.getTime() + 1000);
}

/** Writes the stamp, and keeps it true from then on: another language, another day, the computer woken up. */
export async function keepStamp() {
  if (begun) return;
  begun = true;
  i18n.on("languageChanged", write);
  document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && write());
  version = await invoke<{ version: string }>("app_info").then(
    (info) => info.version,
    () => null,
  );
  write();
}
