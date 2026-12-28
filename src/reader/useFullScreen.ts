import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { isTauri } from "@tauri-apps/api/core";
import { useLatest } from "../latest";
import { sayFailed } from "../messages";

/**
 * The whole screen, or the window again: the window itself in Armarius, the page in a browser
 * (while developing). Says whether the whole screen is taken.
 */
async function wholeScreen(on: boolean): Promise<boolean> {
  if (isTauri()) {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setFullscreen(on);
    return on;
  }
  if (on && !document.fullscreenElement) await document.documentElement.requestFullscreen?.();
  if (!on && document.fullscreenElement) await document.exitFullscreen?.();
  return on;
}

/**
 * The whole screen (F11), the menu and the tabs hidden with it: whether it is taken, and what takes
 * it or gives it back. `wide`: the menu is hidden; `showing`: the book's tab is the one shown.
 */
export function useFullScreen({ wide, onWide, showing }: { wide: boolean; onWide: (wide: boolean) => void; showing: boolean }): [full: boolean, toggle: () => void] {
  const { t } = useTranslation();
  /** The whole screen is taken; with the menu hidden or not before it, to be put back. */
  const [full, setFull] = useState<{ wideBefore: boolean } | null>(null);
  // whether the screen is taken, for the clean-up when the tab closes
  const fullNow = useLatest(full);

  /** F11: the whole screen, the menu and the tabs hidden; F11 or Escape again: the window as it was. */
  const toggle = () => {
    const was = full;
    setFull(was ? null : { wideBefore: wide });
    if (!was) onWide(true);
    else onWide(was.wideBefore);
    wholeScreen(!was).catch((e) => {
      // (the system refused: the window stays as it is, the menu as it was)
      setFull(null);
      if (!was) onWide(wide);
      sayFailed(t("said.fullScreenRefused"), e, { once: "reading.full" });
    });
  };

  // the whole screen is left with the book: when another tab or the library is shown, or the tab closed
  useEffect(() => {
    if (!showing && fullNow.current) {
      // eslint-disable-next-line react-hooks/set-state-in-effect -- the whole screen is given back as the book leaves it
      setFull(null);
      void wholeScreen(false).catch(() => {});
    }
  }, [showing, fullNow]);
  useEffect(
    () => () => {
      if (fullNow.current) void wholeScreen(false).catch(() => {});
    },
    [fullNow],
  );
  // a browser's own way out of the whole screen (Escape, while developing) is followed
  useEffect(() => {
    const left = () => {
      if (!document.fullscreenElement && fullNow.current && !isTauri()) {
        onWide(fullNow.current.wideBefore);
        setFull(null);
      }
    };
    document.addEventListener("fullscreenchange", left);
    return () => document.removeEventListener("fullscreenchange", left);
  }, [onWide, fullNow]);

  return [!!full, toggle];
}
