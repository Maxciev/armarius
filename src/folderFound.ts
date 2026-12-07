// The way from the list of messages to what a reading of the folder found, in "My library"
// (Settings): the line said when a reading finds something to settle leads there.

import i18n from "i18next";
import { say } from "./messages";

let goToSettings: () => void = () => {};
let wanted = false;

/** How the window opens Settings (`App.tsx`). */
export function whereSettingsAre(go: () => void): void {
  goToSettings = go;
}

/** Opens "My library" at what the last reading found. */
export function showFound(): void {
  wanted = true;
  goToSettings();
}

/** Whether the page was opened to show what was found (once): it then takes the focus there. */
export function takeFoundWanted(): boolean {
  const was = wanted;
  wanted = false;
  return was;
}

/**
 * Says, once, that a reading found things to settle (copies a sync tool left, files a cut left
 * half written, books' folders with no card), with the way to them. Nothing when there are none.
 */
export function sayFound(count: number): void {
  if (!count) return;
  say(i18n.t("found.said", { n: new Intl.NumberFormat(i18n.language).format(count) }), { once: "found", next: { label: i18n.t("found.see"), run: showFound } });
}
