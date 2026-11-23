// Light or dark: the system's choice by default, or the user's own on this device.

export type Theme = "system" | "light" | "dark";

const KEY = "librarian.theme";

export function storedTheme(): Theme {
  try {
    const value = localStorage.getItem(KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

/** What the system asks for. */
export function systemIsDark(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-color-scheme: dark)").matches;
}

/** The theme actually shown. */
export function effectiveTheme(theme: Theme): "light" | "dark" {
  return theme === "system" ? (systemIsDark() ? "dark" : "light") : theme;
}

/** Shows the theme and remembers it ("system" forgets the user's choice). */
export function applyTheme(theme: Theme) {
  const root = document.documentElement;
  if (theme === "system") delete root.dataset.theme;
  else root.dataset.theme = theme;
  try {
    if (theme === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, theme);
  } catch {
    // the choice simply lasts until the window closes
  }
}
