// What a theme's dress writes over the line of a page's title (`styles/21-neon.css`): the version of
// Armarius that runs and the day, "V0.9 // 21-12-2026", the day's parts in the order of the language
// shown. Kept as a value on <html>, `--stamp`, for the stylesheet to draw.

import { invoke } from "@tauri-apps/api/core";
import { sayingDay, sayingVersion } from "./consoleStrip";
import i18n from "./i18n";

let version: string | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
let begun = false;

function write() {
  const now = new Date();
  const said = [version && sayingVersion(version), sayingDay(now, i18n.language)].filter(Boolean).join(" // ");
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
