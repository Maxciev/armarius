// Settings › Design: how the app looks on this device (kept here, like the theme).
// Each choice is shown by an attribute on <html> that the stylesheet reads (`styles/14-design.css`), except the size,
// which zooms the whole window.

import { createContext, useContext, useEffect, useRef, type RefObject } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { wheelZooms } from "./mac";
import { themeOptions } from "./theme";

export type Density = "xsmall" | "small" | "medium" | "large" | "xlarge";
export type Accent = "theme" | "blue" | "burgundy" | "amber" | "violet" | "teal" | "graphite";
export type EveningMode = "off" | "scheduled" | "always";
export type UiSize = 100 | 115 | 130;

export interface Design {
  /** How large the covers of the wall are. */
  density: Density;
  /** The colour of buttons and links; "theme" keeps the theme's own. */
  accent: Accent;
  /** Warmer, dimmer colours in the evening. */
  evening: { mode: EveningMode; from: string; to: string };
  /** Covers standing on wooden shelves. */
  shelves: boolean;
  /** The whole interface, in percent. */
  size: UiSize;
  /** Stronger text and lines. */
  highContrast: boolean;
}

export const DENSITIES: Density[] = ["xsmall", "small", "medium", "large", "xlarge"];
export const ACCENTS: Accent[] = ["theme", "blue", "burgundy", "amber", "violet", "teal", "graphite"];
/** The colour shown on each accent's button (the light theme's). */
export const ACCENT_SWATCH: Record<Accent, string> = {
  theme: "#0b6e4f",
  blue: "#1f5fa8",
  burgundy: "#8e2c3a",
  amber: "#9a4d0e",
  violet: "#5d3f9e",
  teal: "#0f6f78",
  graphite: "#3d3a35",
};
export const EVENING_MODES: EveningMode[] = ["off", "scheduled", "always"];
export const UI_SIZES: UiSize[] = [100, 115, 130];

/** The smallest width of a cover on the wall, in pixels, for each density. */
export const COVER_WIDTH: Record<Density, number> = { xsmall: 84, small: 104, medium: 132, large: 176, xlarge: 236 };
/** The width of the covers stacked on a card of the Series and Authors pages, for each density. */
export const STACK_WIDTH: Record<Density, number> = { xsmall: 64, small: 80, medium: 96, large: 124, xlarge: 160 };

/** One size up (+1) or down (-1), as Ctrl and the wheel do; the same at either end. */
export function nextDensity(density: Density, step: 1 | -1): Density {
  const at = DENSITIES.indexOf(density) + step;
  return DENSITIES[Math.min(DENSITIES.length - 1, Math.max(0, at))];
}

export const DEFAULT_DESIGN: Design = {
  density: "medium",
  accent: "theme",
  evening: { mode: "off", from: "21:00", to: "07:00" },
  shelves: false,
  size: 100,
  highContrast: false,
};

const KEY = "armarius.design";
const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;

/** What was chosen on this device; anything unknown falls back to the default. */
export function storedDesign(): Design {
  let raw: Partial<Design> = {};
  try {
    raw = JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {};
  } catch {
    // nothing kept, or something unreadable: the defaults
  }
  const pick = <T>(value: unknown, allowed: readonly T[], fallback: T): T => (allowed.includes(value as T) ? (value as T) : fallback);
  const evening = (raw.evening ?? {}) as Partial<Design["evening"]>;
  return {
    density: pick(raw.density, DENSITIES, DEFAULT_DESIGN.density),
    accent: pick(raw.accent, ACCENTS, DEFAULT_DESIGN.accent),
    evening: {
      mode: pick(evening.mode, EVENING_MODES, DEFAULT_DESIGN.evening.mode),
      from: typeof evening.from === "string" && TIME.test(evening.from) ? evening.from : DEFAULT_DESIGN.evening.from,
      to: typeof evening.to === "string" && TIME.test(evening.to) ? evening.to : DEFAULT_DESIGN.evening.to,
    },
    shelves: raw.shelves === true,
    size: pick(raw.size, UI_SIZES, DEFAULT_DESIGN.size),
    highContrast: raw.highContrast === true,
  };
}

/** True when the evening colours should show at this time ("HH:MM" bounds; the span may cross midnight). */
export function eveningActive(evening: Design["evening"], now: Date): boolean {
  if (evening.mode === "always") return true;
  if (evening.mode === "off") return false;
  const minutes = (time: string) => Number(time.slice(0, 2)) * 60 + Number(time.slice(3, 5));
  const at = now.getHours() * 60 + now.getMinutes();
  const from = minutes(evening.from);
  const to = minutes(evening.to);
  if (from === to) return false;
  return from < to ? at >= from && at < to : at >= from || at < to;
}

let zoomShown: number | null = null;

/** Zooms the whole window: the webview's own zoom in the app, CSS zoom in a plain browser. */
async function applySize(size: UiSize) {
  const scale = size / 100;
  if (zoomShown === scale) return;
  zoomShown = scale;
  try {
    await getCurrentWebview().setZoom(scale);
  } catch {
    document.documentElement.style.zoom = scale === 1 ? "" : String(scale);
  }
}

/** The system asks for more contrast (Windows's contrast themes, a Mac's "Increase contrast"). */
export const MORE_CONTRAST = "(prefers-contrast: more), (forced-colors: active)";
export function systemAsksContrast(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia(MORE_CONTRAST).matches;
}

/** Shows the choices (the evening as it should be now). High contrast is the user's choice, or the system's. */
export function applyDesign(design: Design, now = new Date()) {
  const highContrast = design.highContrast || systemAsksContrast();
  const root = document.documentElement.dataset;
  const set = (name: string, value: string | null) => {
    if (value === null) delete root[name];
    else root[name] = value;
  };
  set("accent", design.accent === "theme" ? null : design.accent);
  set("density", design.density === "medium" ? null : design.density);
  set("evening", eveningActive(design.evening, now) ? "on" : null);
  set("contrast", highContrast ? "high" : null);
  // an Armarius theme sets its colours itself: it is told the accent and contrast chosen
  themeOptions({ accent: design.accent === "theme" ? undefined : design.accent, highContrast });
  void applySize(design.size);
}

/** Remembers the choices on this device and shows them. */
export function saveDesign(design: Design) {
  try {
    localStorage.setItem(KEY, JSON.stringify(design));
  } catch {
    // the choice simply lasts until the window closes
  }
  applyDesign(design);
}

/** The design chosen, for the parts of the interface that draw with it (the cover wall), and a way to change it. */
export const DesignContext = createContext<{ design: Design; choose: (design: Design) => void }>({ design: DEFAULT_DESIGN, choose: () => {} });

/**
 * Ctrl (⌘ on a Mac) and the wheel over `scrollRef`: larger or smaller covers, as a zoom (and not a zoom of the
 * whole window). The same on every page that shows covers: the wall, a series, the series, the authors.
 */
export function useWheelZoom(scrollRef: RefObject<HTMLElement | null>) {
  const { design, choose } = useContext(DesignContext);
  const latest = useRef({ design, choose });
  useEffect(() => {
    latest.current = { design, choose };
  });
  useEffect(() => {
    const element = scrollRef.current;
    if (!element) return;
    let last = 0;
    const wheel = (e: WheelEvent) => {
      if (!wheelZooms(e)) return;
      e.preventDefault();
      const now = performance.now();
      if (Math.abs(e.deltaY) < 1 || now - last < 160) return;
      last = now;
      const { design: current, choose: set } = latest.current;
      const next = nextDensity(current.density, e.deltaY < 0 ? 1 : -1);
      if (next !== current.density) set({ ...current, density: next });
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  }, [scrollRef]);
}
