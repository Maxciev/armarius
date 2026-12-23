// The window's look, as every page shares it: the theme and Settings › Design, kept on this device.

import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { applyTheme, themeFile } from "./theme";
import { MORE_CONTRAST, applyDesign, saveDesign, storedDesign, type Design } from "./design";
import { useWindowSetting, watchWindowSettings } from "./windowSettings";

export function useLook() {
  const theme = useWindowSetting("theme");
  // the system changing its own theme (at nightfall, say) redraws the button's label
  const [, redraw] = useState(0);
  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const changed = () => redraw((n) => n + 1);
    query.addEventListener("change", changed);
    return () => query.removeEventListener("change", changed);
  }, []);
  // Settings › Design: the choices kept on this device
  const design = useSyncExternalStore(watchWindowSettings, storedDesign);
  // a bookcase theme always has its shelves; the terminal never (its rows stand free)
  const furniture = themeFile(theme)?.furniture;
  const designContext = useMemo(
    () => ({ design: furniture ? { ...design, shelves: furniture !== "screen" } : design, choose: (next: Design) => saveDesign({ ...next, shelves: design.shelves }) }),
    [design, furniture],
  );
  // the system asking for more contrast, or no longer: shown at once
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const query = window.matchMedia(MORE_CONTRAST);
    const changed = () => applyDesign(design);
    query.addEventListener("change", changed);
    return () => query.removeEventListener("change", changed);
  }, [design]);
  // the evening colours come and go with the clock
  useEffect(() => {
    if (design.evening.mode !== "scheduled") return;
    const timer = window.setInterval(() => applyDesign(design), 30_000);
    return () => window.clearInterval(timer);
  }, [design]);
  return { theme, chooseTheme: applyTheme, design, chooseDesign: saveDesign, designContext };
}
