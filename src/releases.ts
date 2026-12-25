import i18n from "i18next";
import { normalize } from "./library";
import type { ReleaseStore, UnitResult, Volume } from "./types";

const DAY = 24 * 3600;

export interface SeriesReleases {
  series: string;
  /** The units whose results stand for this series (the saga, or its cycles). */
  units: UnitResult[];
  byCycle: boolean;
  volumes: { unit: UnitResult; volume: Volume }[];
}

/** The results that stand for each series: the series itself, or its cycles when it is followed cycle by cycle. */
export function releasesBySeries(store: ReleaseStore | null): Map<string, SeriesReleases> {
  const out = new Map<string, SeriesReleases>();
  if (!store) return out;
  const units = Object.values(store.units);
  const sagas = new Set(units.filter((u) => !u.cycle && u.byCycle).map((u) => u.series));
  for (const unit of units) {
    const useIt = unit.cycle ? sagas.has(unit.series) : !unit.byCycle;
    const entry = out.get(unit.series) ?? { series: unit.series, units: [], byCycle: sagas.has(unit.series), volumes: [] };
    if (!out.has(unit.series)) out.set(unit.series, entry);
    if (!useIt) continue;
    entry.units.push(unit);
    const seen = new Set(entry.volumes.map((v) => normalize(v.volume.title)));
    for (const volume of unit.volumes) {
      const key = normalize(volume.title);
      if (seen.has(key)) continue;
      seen.add(key);
      entry.volumes.push({ unit, volume });
    }
  }
  return out;
}

export interface ListReleases extends SeriesReleases {
  /** The library's names for this list, the one closest to the source's name first. */
  names: string[];
}

/** One list of the source, whatever names the library gives it: books filed under two names
 * ("Dragonriders of Pern" and "The Dragonriders of Pern") lead to the same list, shown once. A
 * volume owned under one name is owned. */
export function releasesByList(store: ReleaseStore | null): ListReleases[] {
  const out: ListReleases[] = [];
  const byList = new Map<string, ListReleases>();
  for (const series of releasesBySeries(store).values()) {
    const urls = series.units.map((u) => u.sourceUrl);
    const key = urls.length && urls.every(Boolean) ? [...new Set(urls)].sort().join("\n") : null;
    const same = key ? byList.get(key) : undefined;
    if (!same) {
      const entry: ListReleases = { ...series, volumes: [...series.volumes], names: [series.series] };
      out.push(entry);
      if (key) byList.set(key, entry);
      continue;
    }
    same.names.push(series.series);
    for (const entry of series.volumes) {
      const title = normalize(entry.volume.title);
      const at = same.volumes.findIndex((v) => normalize(v.volume.title) === title);
      if (at < 0) same.volumes.push(entry);
      else if (entry.volume.status === "owned" && same.volumes[at].volume.status !== "owned") same.volumes[at] = entry;
    }
  }
  for (const list of out) {
    if (list.names.length < 2) continue;
    const source = normalize(list.units.map((u) => u.sourceName ?? "").join(" "));
    const close = (name: string) => (source.includes(normalize(name)) ? 0 : 1);
    list.names.sort((a, b) => close(a) - close(b) || a.localeCompare(b));
    list.series = list.names[0];
  }
  return out;
}

export function isNew(unit: UnitResult, volume: Volume, now = Date.now() / 1000): boolean {
  return volume.firstSeen > unit.firstCheckedAt && now - volume.firstSeen < 30 * DAY;
}

/** The volume's release day as a time, or null when the source gave no usable date. */
export function releaseTime(volume: Volume): number | null {
  if (!volume.date || !/^\d{4}-\d{2}-\d{2}/.test(volume.date)) return null;
  const time = Date.parse(`${volume.date.slice(0, 10)}T00:00:00Z`);
  return Number.isNaN(time) ? null : time;
}

/** Released in the last twelve months. */
export function isRecent(volume: Volume, now = Date.now()): boolean {
  const released = releaseTime(volume);
  return released !== null && now - released < 365 * DAY * 1000 && released <= now;
}

export function fmtReleaseDate(volume: Volume): string | null {
  const released = releaseTime(volume);
  // Sources write "YYYY-01-01" when they only know the year: show the year alone.
  if (released !== null && !volume.date!.slice(0, 10).endsWith("-01-01")) {
    return new Intl.DateTimeFormat(i18n.language, { dateStyle: "long", timeZone: "UTC" }).format(new Date(released));
  }
  if (volume.year) return String(volume.year);
  return released !== null ? volume.date!.slice(0, 4) : null;
}

export function fmtDateTime(seconds: number): string {
  return new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium", timeStyle: "short" }).format(new Date(seconds * 1000));
}

const SOURCES: Record<string, string> = {
  hardcover: "Hardcover",
  isfdb: "ISFDB",
  wikidata: "Wikidata",
  openlibrary: "Open Library",
  apple: "Apple Books",
  googlebooks: "Google Books",
  bnf: "BnF",
  wikipedia: "Wikipedia",
};

export function sourceLabel(source: string | null): string {
  return source ? (SOURCES[source.toLowerCase()] ?? source) : "";
}

/** Upcoming volumes first by date, unknown dates last. */
export function byReleaseDate(a: Volume, b: Volume): number {
  const key = (v: Volume) => (releaseTime(v) !== null ? v.date!.slice(0, 10) : v.year ? `${v.year}-12-31` : "9999");
  const da = key(a);
  const db = key(b);
  return da.localeCompare(db);
}
