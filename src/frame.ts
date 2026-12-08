// The frame of the window as it was last shown (the page's ground, the column, the ink), kept on
// this device for `index.html`: its first script (`public/frame.js`) paints that frame before the
// window's script and its styles have come, so that the window opens in its own colours.
//
// Only colours can be kept: the textures of a bookcase (the grain of its wood, its wallpaper)
// are drawn by the script, and come with it.

const KEY = "armarius.frame";

/** What `index.html` reads under "armarius.frame": keep the two in step. */
export interface Frame {
  /** The page's ground, the column and the ink, as CSS colours; none for the system's own light or dark. */
  bg?: string;
  column?: string;
  ink?: string;
  dark?: boolean;
  /** The evening's warm veil is on. */
  evening?: boolean;
}

// what the first script of `index.html` sets on <html>, given back to the styles once the theme is painted
const EARLY = ["--bg", "--sidebar", "--ink", "color-scheme"];

/** Takes off <html> the colours `index.html` painted early: the theme paints its own right after. */
export function forgetEarlyFrame() {
  for (const name of EARLY) document.documentElement.style.removeProperty(name);
}

/** The frame as the window shows it now, read from the colours the styles give <html>. */
export function frameShown(followsSystem: boolean): Frame {
  const root = document.documentElement;
  const evening = root.dataset.evening === "on" || undefined;
  // the system's light or dark is painted by `index.html` itself, as the system asks then
  if (followsSystem) return { evening };
  const style = getComputedStyle(root);
  const read = (name: string) => style.getPropertyValue(name).trim();
  const [bg, column, ink] = [read("--bg"), read("--sidebar"), read("--ink")];
  // (styles not there: nothing worth keeping)
  if (!bg || !column) return { evening };
  return { bg, column, ink: ink || undefined, dark: root.dataset.theme === "dark", evening };
}

/** Keeps the frame for the next opening. */
export function keepFrame(frame: Frame) {
  try {
    const kept = JSON.stringify(frame);
    if (localStorage.getItem(KEY) !== kept) localStorage.setItem(KEY, kept);
  } catch {
    // the next opening paints the plain light or dark first
  }
}
