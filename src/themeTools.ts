// The tools of the connector that touch the themes (docs/CONNECTOR.md, "A theme"): what the window
// answers when an assistant tries a theme, asks to keep the one tried or drops it. A theme tried is worn
// by the page that shows everything (`components/Specimen.tsx`) and is written nowhere until it is
// kept, which only the user's press on the bar does: a window closed on a trial opens as it was before it.
//
// Read when it is first asked for (`connector.ts`): nothing of it is in the window's first file.

import i18n from "./i18n";
import { addCustomTheme, removeCustomTheme, storedCustomThemes } from "./customThemes";
import { say } from "./messages";
import { READY_MADE_ORDER } from "./readyMade";
import { wearSettings } from "./setup";
import { storedTheme, themeTried, tryOn, type Theme } from "./theme";
import { FORMAT, themeFormat, type Key, type Takes } from "./themeFormat";
import { BUILT_IN_ORDER, CONTRAST_CHECKS, contrast, drawnScene, readThemeFile, themeVars, type ThemeFile } from "./themes";
import { windowSetting } from "./windowSettings";
import { lookName } from "./components/Looks";

// ---------------------------------------------------------------- What is said of a file

export interface Problem {
  /** "format": a key missing or not of its kind; "contrast": words that would not read. */
  kind: "format" | "contrast";
  key: string;
  /** For a contrast: what it stands on. */
  on?: string;
  wanted?: string | number;
  got?: string | number;
}
export interface Moved {
  key: string;
  from: unknown;
  to: unknown;
}
export interface Report {
  problems: Problem[];
  /** What was given and is not understood, or not taken. */
  dropped: string[];
  /** What is not worn as it was given. */
  moved: Moved[];
  /** Every contrast that is checked, whether it holds or not. */
  measured: { key: string; on: string; ratio: number; min: number }[];
}

type Given = Record<string, unknown>;
const isObject = (value: unknown): value is Given => !!value && typeof value === "object" && !Array.isArray(value);
const at = (of: unknown, path: string): unknown => path.split(".").reduce<unknown>((value, name) => (isObject(value) ? value[name] : undefined), of);
const isNumber = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);

/** Something given, short enough to be said back. */
const short = (value: unknown): string => (typeof value === "string" ? value : (JSON.stringify(value) ?? "nothing")).slice(0, 40);

const wanted = (takes: Takes): string => (takes.kind === "exactly" ? String(takes.value) : takes.kind === "colour" ? '"#rrggbb"' : takes.kind);

/** Whether a value is of its key's kind, though it may be out of its bounds. */
function ofItsKind(takes: Takes, value: unknown): boolean {
  switch (takes.kind) {
    case "colour":
      return typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value);
    case "one":
      return typeof value === "string" && takes.of.includes(value);
    case "yesNo":
      return typeof value === "boolean";
    case "number":
      return isNumber(value);
    case "three":
      return Array.isArray(value) && value.length === 3 && value.every(isNumber);
    case "text":
      return typeof value === "string" && !!value.trim();
    case "exactly":
      return value === takes.value;
  }
}

const plain = (value: unknown) => JSON.stringify(typeof value === "string" ? value.trim().toLowerCase() : value === false ? undefined : value);

/** What became of what was given: each key that is not in the theme, or not as it was. */
function compared(raw: Given, theme: ThemeFile): Pick<Report, "dropped" | "moved"> {
  const known = new Map<string, Key>(FORMAT.map((key) => [key.at, key]));
  const groups = new Set(FORMAT.filter((key) => key.at.includes(".")).map((key) => key.at.split(".")[0]));
  const dropped: string[] = [];
  const moved: Moved[] = [];
  const look = (path: string, value: unknown): void => {
    const key = known.get(path);
    const now = at(theme, path);
    if (key && plain(value) === plain(now)) return;
    if (key && now !== undefined && ofItsKind(key.takes, value)) moved.push({ key: path, from: value, to: now });
    else dropped.push(path.slice(0, 60));
  };
  for (const [name, value] of Object.entries(raw)) {
    if (value === null || value === undefined) continue;
    // (a whole part that is not there: said once, not key by key)
    if (!groups.has(name)) look(name, value);
    else if (!isObject(value) || (Object.keys(value).length && at(theme, name) === undefined)) dropped.push(name);
    else for (const [inner, one] of Object.entries(value)) if (one !== null && one !== undefined) look(`${name}.${inner}`, one);
  }
  return { dropped: dropped.slice(0, 30), moved };
}

/** The colours a theme is worn in that are not those of its file: moved until they read (`themeVars`). */
function movedToRead(theme: ThemeFile): Moved[] {
  const c = theme.colors;
  const vars = themeVars(theme);
  const worn: [string, string, string][] = [
    ["colors.ink", c.ink, vars["--ink"]],
    ["colors.muted", c.muted, vars["--muted"]],
    ["colors.sidebarInk", c.sidebarInk, vars["--sidebar-ink"]],
    ["colors.accent", c.accent, vars["--accent"]],
    ["colors.accentInk", c.accentInk, vars["--accent-ink"]],
    [c.surfaceInk ? "colors.surfaceInk" : "colors.ink (on the panels)", c.surfaceInk ?? c.ink, vars["--surface-ink"]],
    [c.surfaceAccent ? "colors.surfaceAccent" : "colors.accent (on the panels)", c.surfaceAccent ?? c.accent, vars["--surface-accent"]],
  ];
  const scene = drawnScene(theme);
  if (theme.scene && scene) worn.push(["scene.line", theme.scene.line, scene.line], ["scene.light", theme.scene.light, scene.light]);
  return worn.filter(([, from, to]) => from !== to).map(([key, from, to]) => ({ key, from, to }));
}

const CHECKED: Record<string, { key: string; on: string }> = {
  ink: { key: "colors.ink", on: "colors.bg" },
  inkSurface: { key: "colors.ink", on: "colors.surface" },
  muted: { key: "colors.muted", on: "colors.bg" },
  sidebar: { key: "colors.sidebarInk", on: "colors.sidebar" },
  accentInk: { key: "colors.accentInk", on: "colors.accent" },
  accent: { key: "colors.accent", on: "colors.bg" },
};
// (never rounded up: 6.96 is not 7)
const figure = (ratio: number) => Math.floor(ratio * 100) / 100;

const ADDRESS = /[a-z][a-z0-9+.-]*:\/\/|^\s*\/\/|\burl\s*\(|\bwww\.|\b(data|javascript|file|blob):\S/i;

/**
 * The values that hold an address (a picture's, a style sheet's, a page's), wherever they are. A
 * theme has none to give, and Armarius would ask nothing of it; an assistant steered into putting
 * one there is told no, rather than shown a theme without it.
 */
function addresses(value: unknown, path = ""): Problem[] {
  if (typeof value === "string") return ADDRESS.test(value) ? [{ kind: "format", key: path.slice(0, 60), wanted: "no address", got: short(value) }] : [];
  if (!value || typeof value !== "object") return [];
  return Object.entries(value).flatMap(([name, one]) => addresses(one, path ? `${path}.${name}` : name));
}

/** Reads a theme an assistant gives: the theme when it is taken, and what is to be said of it. */
export function readTried(raw: unknown): { theme: ThemeFile | null; report: Report } {
  const held = addresses(raw).slice(0, 30);
  if (held.length) return { theme: null, report: { problems: held, dropped: [], moved: [], measured: [] } };
  const read = readThemeFile(raw);
  const measured: Report["measured"] = [];
  for (const check of CONTRAST_CHECKS) {
    let { key } = CHECKED[check.key];
    const { on } = CHECKED[check.key];
    const isColour = (path: string) => ofItsKind({ kind: "colour" }, at(raw, path));
    if (check.key === "inkSurface" && isColour("colors.surfaceInk")) key = "colors.surfaceInk";
    if (isColour(key) && isColour(on)) measured.push({ key, on, ratio: figure(contrast(at(raw, key) as string, at(raw, on) as string)), min: check.min });
  }
  if ("theme" in read) {
    const { dropped, moved } = compared(raw as Given, read.theme);
    return { theme: read.theme, report: { problems: [], dropped, moved: [...moved, ...movedToRead(read.theme)], measured } };
  }
  const problems = read.problems.flatMap((problem): Problem[] => {
    if (problem.kind === "contrast") return [];
    const key = FORMAT.find((one) => one.at === problem.detail || one.at === `colors.${problem.detail}`)!;
    return [{ kind: "format", key: key.at, wanted: wanted(key.takes), got: short(at(raw, key.at)) }];
  });
  for (const { key, on, ratio, min } of measured) if (ratio < min) problems.push({ kind: "contrast", key, on, wanted: min, got: ratio });
  return { theme: null, report: { problems, dropped: [], moved: [], measured } };
}

// ---------------------------------------------------------------- The tools

/** How the last trial ended, for an assistant that would keep it after that. */
let ended = "nothing was tried";
/** Whether the assistant asked that the theme tried be kept: the bar says it (`watchTrial`). */
let asks = false;
export const keepAsked = (): boolean => asks;
/** Counted up each time the window changes what it shows for a trial: see `pictured`. */
let turn = 0;

/** `themeTry`: the theme worn as a trial, or why it is not taken. A theme refused leaves the trial before it as it is. */
export async function themeTry(payload: unknown): Promise<{ ok: boolean } & Report> {
  const { theme, report } = readTried(at(payload, "file"));
  if (theme) {
    turn++;
    asks = false;
    await tryOn(theme);
  }
  return { ok: !!theme, ...report };
}

const noTrial = () => ({ code: "connectorNoTrial", detail: ended });

/**
 * `themeKeep`: an assistant keeps nothing (docs/CONNECTOR.md, decision 5). It asks, under this name,
 * and the bar says so; the user's press is what keeps.
 */
export function askToKeep(name?: string): { waiting: true; name: string } {
  const tried = themeTried();
  if (!tried) throw noTrial();
  const file = name?.trim() ? { ...tried, name: name.trim().slice(0, 60) } : tried;
  asks = true;
  void tryOn(file);
  return { waiting: true, name: file.name };
}

/**
 * The theme tried is kept among the user's, and worn: by the bar's button and nothing else, so one
 * theme a press. It is worn as it was seen, in its own accent; said with what takes it back.
 */
export function keepTried(): void {
  const file = themeTried();
  if (!file) return;
  const before = { theme: storedTheme(), accent: windowSetting("accent") };
  const id = addCustomTheme(file);
  ended = "it was kept";
  turn++;
  void tryOn(null);
  wearSettings({ theme: `custom:${id}`, accent: "theme" });
  say(i18n.t("settings.themeImported", { name: file.name }), {
    next: {
      label: i18n.t("gesture.undo"),
      run: () => {
        wearSettings(before);
        removeCustomTheme(id);
      },
    },
  });
}

/** The window given back as it was. `why`: said to an assistant that would keep the trial after that. */
export function dropTried(why = "it was dropped"): boolean {
  if (!themeTried()) return false;
  ended = why;
  turn++;
  void tryOn(null);
  return true;
}

/** `themesList`: every theme there is, the user's own among them, and the one worn. */
export function themesList(): { themes: { id: string; name: string; kept: boolean }[]; worn: string; trying?: string } {
  const shipped: Theme[] = ["system", "light", "dark", "terminal", ...READY_MADE_ORDER, ...BUILT_IN_ORDER];
  const english = i18n.getFixedT("en");
  const kept = storedCustomThemes().map(({ id, file }) => ({ id: `custom:${id}`, name: file.name, kept: true }));
  const worn = storedTheme();
  const tried = themeTried();
  return {
    themes: [...shipped.map((id) => ({ id, name: lookName(english, id), kept: false })), ...kept],
    worn,
    ...(tried ? { trying: tried.name } : {}),
  };
}

const frame = () =>
  new Promise<void>((done) => {
    // (a window that is minimized draws no frame)
    const late = setTimeout(done, 100);
    requestAnimationFrame(() => {
      clearTimeout(late);
      done();
    });
  });

/**
 * `picture`: answers once the page that shows everything is drawn whole, its letters and its
 * materials come; what takes the picture (the Rust side) comes after. Only that page is ever
 * pictured: it holds nothing of the user's library. The trial may end while the picture is being
 * taken, and the window be itself again on it: `pictured` says whether it did, and a picture is
 * thrown away unless the page was there from before it to after it.
 */
export async function readyForPicture(): Promise<{ turn: number; zoom: number }> {
  for (let i = 0; i < 40 && themeTried() && !document.querySelector(".specimen"); i++) await new Promise((done) => setTimeout(done, 50));
  if (!themeTried() || !document.querySelector(".specimen")) throw noTrial();
  await document.fonts?.ready;
  await Promise.all([...document.querySelectorAll<HTMLImageElement>(".specimen img")].map((img) => img.decode?.().catch(() => {})));
  // (nothing moves meanwhile: a title caught as it flickers would be judged so)
  document.querySelector<HTMLElement>(".specimen")?.setAttribute("data-still", "");
  await frame();
  await frame();
  return { turn, zoom: windowSetting("size") / 100 };
}

/** What the bridge asks of the themes, by its kind (`connector.ts`). */
export const THEME_KINDS: Record<string, (payload: unknown) => unknown> = {
  themeFormat: () => themeFormat(),
  themesList: () => themesList(),
  themeTry,
  themeKeep: (payload) => askToKeep(typeof at(payload, "name") === "string" ? (at(payload, "name") as string) : undefined),
  themeDrop: (payload) => ({ dropped: dropTried(at(payload, "left") === true ? "the assistant that tried it was gone" : undefined) }),
  picture: () => readyForPicture(),
  pictured: (payload) => {
    const page = document.querySelector(".specimen");
    page?.removeAttribute("data-still");
    return { whole: at(payload, "turn") === turn && !!page };
  },
};
