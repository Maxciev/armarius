// The tools of the connector that touch the layout (docs/CONNECTOR.md, "The layout"): what the
// window answers when an assistant reads the settings of the look and the layout
// (`windowSettings.ts`), tries some, asks to keep them or drops them. A layout tried is worn by a
// page of made-up books (`components/SpecimenLibrary.tsx`) and is written nowhere until it is kept,
// which only the user's press on the bar does: a window closed on a trial opens as it was before it.

import i18n from "./i18n";
import { eveningActive, layoutTried, shownDesign, storedDesign, tryLayout } from "./design";
import { say } from "./messages";
import { wearSettings } from "./setup";
import { effectiveTheme, storedTheme, themeFile } from "./theme";
import { askToKeep, begin, finish } from "./trials";
import { layoutFields, layoutGiven, layoutSchema, layoutValues, windowSettings, type SettingName, type SettingProblem, type WindowSettings } from "./windowSettings";

type Values = Partial<WindowSettings>;
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** `layoutGet`: the settings as they are, what each may be, the user's own fields by name when there are some, and what is being tried, if anything is. */
function layoutGet(): { values: Values; schema: Record<string, unknown>; fields?: ReturnType<typeof layoutFields>; trying?: Values } {
  const trying = layoutTried();
  const fields = layoutFields();
  return { values: layoutValues(), schema: layoutSchema(), ...(fields.length ? { fields } : {}), ...(trying ? { trying } : {}) };
}

/** What the page that shows a layout has no place for: other pages', or what the opening does. */
const ELSEWHERE: readonly SettingName[] = ["readerColumns", "readerWidths", "seriesOrder", "authorsOrder", "tagsOrder", "opening"];

/** Among the settings changed, those the page cannot show now: the assistant, and the user, are told. */
function notSeen(changed: SettingName[]): SettingName[] {
  const now = new Date();
  // (the evening's colours, seen when they come or go; a theme with a furniture of its own says whether there are shelves)
  const evening = eveningActive(storedDesign().evening, now) || eveningActive(shownDesign().evening, now);
  return changed.filter((name) => ELSEWHERE.includes(name) || (!evening && name.startsWith("evening")) || (name === "shelves" && !!themeFile(storedTheme())?.furniture));
}

/** A problem as it is said back: what was given, cut short. */
function told({ key, wanted, got }: SettingProblem): SettingProblem {
  const text = typeof got === "string" ? got : (JSON.stringify(got) ?? "nothing");
  return { key: key.slice(0, 60), ...(wanted ? { wanted } : {}), got: text.length > 120 ? `${text.slice(0, 120)}…` : got };
}

interface Tried {
  ok: boolean;
  problems: SettingProblem[];
  /** The settings that are not as the user has them. */
  changed: SettingName[];
  notSeen: SettingName[];
  /** For the Rust side alone: a picture does again while this is the same. */
  look?: string;
}

/**
 * `layoutTry`: these settings worn as a trial, the others as the user has them. One that is not
 * right refuses them all, and leaves the trial before it as it is.
 */
export async function layoutTry(payload: unknown): Promise<Tried> {
  const { values, problems } = layoutGiven((payload as { values?: unknown } | null)?.values);
  if (problems.length) return { ok: false, problems: problems.slice(0, 30).map(told), changed: [], notSeen: [] };
  const before = layoutValues();
  const tried = Object.fromEntries(Object.entries(values).filter(([name, value]) => !same(value, before[name as SettingName]))) as Values;
  const changed = Object.keys(tried) as SettingName[];
  begin("layout", () => void tryLayout(null));
  await tryLayout(tried);
  const theme = storedTheme();
  return { ok: true, problems: [], changed, notSeen: notSeen(changed), look: JSON.stringify([{ ...before, ...tried }, theme, effectiveTheme(theme), windowSettings().darkColumn, i18n.language]) };
}

/** The window given back as it was. `why`: said to an assistant that would keep the trial after that. */
export const dropLayout = (why = "it was dropped"): boolean => finish("layout", why);

/**
 * The layout tried becomes the user's: by the bar's button and nothing else. Only what the trial
 * changed is written; it is said, with what takes it back.
 */
export function keepLayout(): void {
  const tried = layoutTried();
  if (!tried) return;
  const all = windowSettings();
  const before = Object.fromEntries((Object.keys(tried) as SettingName[]).map((name) => [name, all[name]])) as Values;
  // (written while it is still worn: nothing blinks)
  wearSettings(tried);
  finish("layout", "it was kept");
  say(i18n.t("trial.layoutKept"), { next: { label: i18n.t("gesture.undo"), run: () => wearSettings(before) } });
}

/** What the bridge asks of the layout, by its kind (`connector.ts`). */
export const LAYOUT_KINDS: Record<string, (payload: unknown) => unknown> = {
  layoutGet: () => layoutGet(),
  layoutTry,
  layoutKeep: () => {
    askToKeep("layout");
    return { waiting: true };
  },
  layoutDrop: (payload) => ({ dropped: dropLayout((payload as { left?: unknown } | null)?.left === true ? "the assistant that tried it was gone" : undefined) }),
};
