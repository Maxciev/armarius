// The settings of a layout as the user reads them on the bar of a trial (`components/Specimen.tsx`):
// each one changed, by the name Settings or the library's page gives it, and what it becomes. A
// press on the bar changes these and nothing else, seen on the page or not.

import type { TFunction } from "i18next";
import { GROUP_LABELS, ORDER_LABELS, waysOf } from "./components/LibraryPage";
import { LIBRARY_LOOK } from "./components/BookTable";
import { READER_LOOK } from "./components/ReaderBooks";
import type { Order } from "./questions";
import { windowSettings, type SettingName, type WindowSettings } from "./windowSettings";

type Values = Partial<WindowSettings>;

/** The columns that come and those that go. */
function columns(t: TFunction, labels: Record<string, string>, before: readonly string[], after: readonly string[]): string {
  const come = after.filter((one) => !before.includes(one));
  const go = before.filter((one) => !after.includes(one));
  const said = (mark: string, of: string[]) => (of.length ? `${mark} ${of.map((one) => t(labels[one])).join(", ")}` : "");
  return [said("+", come), said("−", go)].filter(Boolean).join(" ");
}

/** Each setting tried, in words. */
export function layoutSaid(t: TFunction, language: string, tried: Values): string[] {
  const before = windowSettings();
  const after = { ...before, ...tried };
  const yesNo = (is: boolean) => t(is ? "readerBooks.yes" : "readerBooks.no");
  const hour = (time: string) => new Intl.DateTimeFormat(language, { hour: "2-digit", minute: "2-digit" }).format(new Date(2026, 0, 1, Number(time.slice(0, 2)), Number(time.slice(3))));
  const listed = (page: string, by: "size" | "name") => `${t(page)}: ${t(by === "size" ? "series.mostBooks" : "series.name")}`;
  const ordered = () => {
    const ways = waysOf(after.order);
    return t("library.sortByShownWay", { shown: t(ORDER_LABELS[after.order as Exclude<Order, "reading">]), way: t(after.descending ? ways.down : ways.up) });
  };
  const evening = () => {
    const hours = after.evening === "scheduled" ? ` (${hour(after.eveningFrom)} – ${hour(after.eveningTo)})` : "";
    return `${t("settings.evening")}: ${t(`settings.eveningMode.${after.evening}`)}${hours}`;
  };
  const words: Record<Exclude<SettingName, "theme" | "darkColumn">, () => string> = {
    density: () => `${t("settings.covers")}: ${t(`settings.density.${after.density}`)}`,
    accent: () => `${t("settings.accent")}: ${t(`settings.accents.${after.accent}`)}`,
    evening,
    eveningFrom: evening,
    eveningTo: evening,
    shelves: () => `${t("settings.shelves")}: ${yesNo(after.shelves)}`,
    size: () => `${t("settings.size")}: ${t("settings.sizePercent", { size: after.size })}`,
    highContrast: () => `${t("settings.contrast")}: ${yesNo(after.highContrast)}`,
    view: () => `${t("library.viewLabel")}: ${t(after.view === "table" ? "library.viewTable" : "library.viewWall")}`,
    order: ordered,
    descending: ordered,
    group: () => t("library.groupByShown", { shown: t(after.group === "none" ? "library.group.off" : GROUP_LABELS[after.group]) }),
    columns: () => `${t("table.columns")}: ${columns(t, LIBRARY_LOOK.labels, before.columns, after.columns)}`,
    widths: () => t("trial.widths"),
    readerColumns: () => `${t("table.columns")} (${t("nav.reader")}): ${columns(t, READER_LOOK.labels, before.readerColumns, after.readerColumns)}`,
    readerWidths: () => `${t("trial.widths")} (${t("nav.reader")})`,
    seriesOrder: () => listed("nav.series", after.seriesOrder),
    authorsOrder: () => listed("nav.authors", after.authorsOrder),
    tagsOrder: () => listed("nav.tags", after.tagsOrder),
    opening: () => `${t("settings.opening")}: ${t(`settings.openingWays.${after.opening}`)}`,
  };
  // (two settings said in one line are one line)
  return [...new Set((Object.keys(tried) as (keyof typeof words)[]).map((name) => words[name]()))];
}
