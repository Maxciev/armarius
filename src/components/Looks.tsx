// The three themes, each a small picture of the wall, and "follow the system" after them, quieter:
// Settings › Look opens on them, the bookcase composed under them (session 57b; session 50 had
// eight looks, five of them bookcases), and the first minute asks which one while the books come
// (session 52).

import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { composition, type Theme } from "../theme";
import { READY_MADE_ORDER, isReadyMade, readyMade } from "../readyMade";
import { BUILT_IN, BUILT_IN_ORDER, PRESETS, TERMINAL, themeTextures, type BuiltInTheme, type ThemeFile } from "../themes";

/** The three themes, in the maintainer's order ("follow the system" comes after them, apart). */
export const THEMES: Theme[] = ["light", "dark", "terminal"];
/** Those of Settings › Look: the three, then the four of `readyMade/` (session T). The first minute keeps the three. */
export const ALL_THEMES: Theme[] = [...THEMES, ...READY_MADE_ORDER];

/** The plain themes' sheet, desk and accent (`styles/01-values.css`, `02-base.css`), for their small picture. */
function plainFile(dark: boolean): ThemeFile {
  const colors = dark
    ? {
        bg: "#1f1d1a",
        surface: "#292622",
        surface2: "#34302b",
        sidebar: "#131210",
        sidebarInk: "#eee8de",
        ink: "#eee8de",
        muted: "#ada597",
        line: "#34302b",
        lineStrong: "#4a453d",
        accent: "#74d0aa",
        accentInk: "#0d261c",
      }
    : {
        bg: "#fffdf9",
        surface: "#f5f0e8",
        surface2: "#ece5d9",
        sidebar: "#e7e0d3",
        sidebarInk: "#1f1c17",
        ink: "#1f1c17",
        muted: "#5f584d",
        line: "#ebe4d8",
        lineStrong: "#d6cdbe",
        accent: "#1c5b45",
        accentInk: "#ffffff",
      };
  return { armariusTheme: 1, name: "", dark, colors };
}
const PLAIN = { light: plainFile(false), dark: plainFile(true) };

/** Whether a look is the one shown: a bookcase ready made is also its own composition. */
export function isLook(theme: Theme, look: Theme): boolean {
  if (theme === look) return true;
  if (!(BUILT_IN_ORDER as string[]).includes(look)) return false;
  const composed = composition(theme);
  const preset = PRESETS[look as BuiltInTheme];
  return !!composed && composed[0] === preset[0] && composed[1] === preset[1];
}

/** A look's name, in the words of Settings. */
export function lookName(t: TFunction, look: Theme): string {
  if (isReadyMade(look)) return t(`theme.ready.${look}`);
  return look === "light"
    ? t("theme.toLight")
    : look === "dark"
      ? t("theme.toDark")
      : look === "terminal"
        ? t("theme.terminal")
        : look === "system"
          ? t("theme.system")
          : look === "paper"
            ? t("settings.materials.cream")
            : look === "english"
              ? t("settings.leathers.green")
              : t(`settings.materials.${look}`);
}

/** A theme's small picture: the plain ones drawn from their values, the terminal from its file. */
function themeSampleFile(look: Theme): ThemeFile {
  if (isReadyMade(look)) return readyMade(look);
  return look === "light" || look === "dark" ? PLAIN[look] : look === "terminal" ? TERMINAL : BUILT_IN[look as BuiltInTheme];
}

/** The themes, then "follow the system" on a line of its own, smaller; one chosen: shown at once. */
export function LookGallery({ looks = THEMES, theme, onTheme, labelledBy }: { looks?: Theme[]; theme: Theme; onTheme: (theme: Theme) => void; labelledBy: string }) {
  const { t } = useTranslation();
  return (
    <div className="theme-gallery looks" role="radiogroup" aria-labelledby={labelledBy}>
      {looks.map((look, i) => (
        <button key={look} type="button" role="radio" className="theme-card" aria-checked={isLook(theme, look)} onClick={() => onTheme(look)}>
          <ThemeSample file={themeSampleFile(look)} order={i} />
          <span className="theme-card-name">{lookName(t, look)}</span>
        </button>
      ))}
      <button type="button" role="radio" className="chip look-system" aria-checked={theme === "system"} onClick={() => onTheme("system")}>
        <i className="look-system-mark" aria-hidden="true" />
        {lookName(t, "system")}
      </button>
    </div>
  );
}

/** A theme in small: its column, its page with a few books, its accent (the materials come a moment later). */
export function ThemeSample({ file, order }: { file: ThemeFile; order: number }) {
  const [textures, setTextures] = useState<Record<string, string>>({});
  useEffect(() => {
    // one after another, so that opening Settings does not stall
    const timer = window.setTimeout(() => setTextures(themeTextures(file, 0.5)), 40 + order * 25);
    return () => window.clearTimeout(timer);
  }, [file, order]);
  const books = ["#7a3b2e", "#2f4f6f", "#c9a24a", "#3d5c3a"];
  const layer = (name: string, color: string) => (textures[name] && textures[name] !== "none" ? `${textures[name]}, ${color}` : color);
  return (
    <span className="theme-sample" aria-hidden="true">
      <span style={{ background: layer("--sidebar-texture", file.colors.sidebar) }} />
      <span style={{ background: layer("--bg-texture", file.colors.bg) }}>
        {books.map((color) => (
          <i key={color} style={{ background: color, height: 30 }} />
        ))}
        <b style={{ background: file.colors.accent }} />
      </span>
    </span>
  );
}
