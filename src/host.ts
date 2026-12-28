// The desktop the window is on, where that desktop has a look of its own in Armarius: Omarchy,
// whose theme is one of those shipped (`readyMade/omarchy.json`). The program says so before the
// page's scripts (`src-tauri/src/desktop.rs`); nothing is said on Windows, on a Mac, on any other
// Linux, or in a browser.
//
// Such a desktop's theme is what the window wears until the user chooses another: on Omarchy,
// Armarius opens in Omarchy's theme the first time, not in the plain light or dark. A choice made
// since, "follow the system" among them, is kept as any other (`windowSettings.ts`).

import type { ReadyMade } from "./readyMade";

/** The theme of each desktop that has one, by the name the program gives it. */
const THEMES: ReadonlyMap<string, ReadyMade> = new Map([["omarchy", "tiles"]]);

/** The name the program gave the desktop, if any. */
function desktop(): string | null {
  const said = (globalThis as { __ARMARIUS_DESKTOP__?: unknown }).__ARMARIUS_DESKTOP__;
  return typeof said === "string" ? said : null;
}

/** The theme the desktop asks for, where it has one. */
export function desktopTheme(): ReadyMade | null {
  return THEMES.get(desktop() ?? "") ?? null;
}
