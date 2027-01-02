// Settings › Design: how the app looks on this device (kept with the window's other settings, `windowSettings.ts`).
// Each choice is shown by an attribute on <html> that the stylesheet reads (`styles/14-design.css`), except the size,
// which zooms the whole window.

import { createContext, useContext, useEffect, useRef, type RefObject } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { wheelZooms } from "./mac";
import { ofWindow } from "./pinch";
import { tellTrial, themeOptions } from "./theme";
import { DENSITIES, SETTINGS, keepSettings, windowSettings, type WindowSettings } from "./windowSettings";

export { ACCENTS, DENSITIES, EVENING_MODES, UI_SIZES } from "./windowSettings";
export type Density = WindowSettings["density"];
export type Accent = WindowSettings["accent"];
export type EveningMode = WindowSettings["evening"];
export type UiSize = WindowSettings["size"];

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

/** The smallest width of a cover on the wall, in pixels, for each density. */
export const COVER_WIDTH: Record<Density, number> = { xsmall: 84, small: 104, medium: 132, large: 176, xlarge: 236 };
/** The width of the covers stacked on a card of the Series and Authors pages, for each density. */
export const STACK_WIDTH: Record<Density, number> = { xsmall: 64, small: 80, medium: 96, large: 124, xlarge: 160 };

/** One size up (+1) or down (-1), as Ctrl and the wheel do; the same at either end. */
export function nextDensity(density: Density, step: 1 | -1): Density {
  const at = DENSITIES.indexOf(density) + step;
  return DENSITIES[Math.min(DENSITIES.length - 1, Math.max(0, at))];
}

/** The design among the window's settings, as its own parts hold it. */
const designOf = (all: Pick<WindowSettings, "density" | "accent" | "evening" | "eveningFrom" | "eveningTo" | "shelves" | "size" | "highContrast">): Design => ({
  density: all.density,
  accent: all.accent,
  evening: { mode: all.evening, from: all.eveningFrom, to: all.eveningTo },
  shelves: all.shelves,
  size: all.size,
  highContrast: all.highContrast,
});

export const DEFAULT_DESIGN: Design = designOf({
  density: SETTINGS.density.usual,
  accent: SETTINGS.accent.usual,
  evening: SETTINGS.evening.usual,
  eveningFrom: SETTINGS.eveningFrom.usual,
  eveningTo: SETTINGS.eveningTo.usual,
  shelves: SETTINGS.shelves.usual,
  size: SETTINGS.size.usual,
  highContrast: SETTINGS.highContrast.usual,
});

let shown = DEFAULT_DESIGN;
/** What was chosen on this device (the same object until something of it changes). */
export function storedDesign(): Design {
  const now = designOf(windowSettings());
  if (JSON.stringify(now) !== JSON.stringify(shown)) shown = now;
  return shown;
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

/** The layout tried on by an assistant: the settings it changes, the others being the user's (see `tryLayout`). */
let tried: Partial<WindowSettings> | null = null;
export const layoutTried = (): Partial<WindowSettings> | null => tried;
/** The design as the window shows it: the one chosen, with what is tried of it. */
export const shownDesign = (): Design => (tried ? designOf({ ...windowSettings(), ...tried }) : storedDesign());

/**
 * Settings worn as a trial (null: no longer), over those chosen, and written nowhere: their design
 * is shown at once, and the page of made-up books shows the rest (`components/SpecimenLibrary.tsx`).
 * Settled once the interface has its size.
 */
export function tryLayout(values: Partial<WindowSettings> | null): Promise<void> {
  tried = values;
  applyDesign(storedDesign());
  tellTrial();
  return sized;
}

let zoomShown: number | null = null;
/** Settled once the size asked last is the one shown. */
let sized = Promise.resolve();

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

/** Shows the choices (the evening as it should be now), or what is tried in their place. High contrast is the user's choice, or the system's. */
export function applyDesign(chosen: Design, now = new Date()) {
  const design = tried ? shownDesign() : chosen;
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
  themeOptions({ accent: design.accent === "theme" ? undefined : design.accent, highContrast, tried: !!tried });
  sized = applySize(design.size);
}

/** Remembers the choices on this device and shows them. */
export function saveDesign(design: Design) {
  const { evening, ...others } = design;
  keepSettings({ ...others, evening: evening.mode, eveningFrom: evening.from, eveningTo: evening.to });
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
      if (!wheelZooms(e) || ofWindow(e)) return;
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
