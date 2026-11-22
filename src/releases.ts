import i18n from "./i18n";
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

export function isNew(unit: UnitResult, volume: Volume, now = Date.now() / 1000): boolean {
  return volume.firstSeen > unit.firstCheckedAt && now - volume.firstSeen < 30 * DAY;
}

/** Released in the last twelve months. */
export function isRecent(volume: Volume, now = Date.now()): boolean {
  if (!volume.date || volume.date.length < 10) return false;
  const released = Date.parse(`${volume.date}T00:00:00Z`);
  return now - released < 365 * DAY * 1000 && released <= now;
}

export function fmtReleaseDate(volume: Volume): string | null {
  // Sources write "YYYY-01-01" when they only know the year: show the year alone.
  if (volume.date && volume.date.length >= 10 && !volume.date.endsWith("-01-01")) {
    return new Intl.DateTimeFormat(i18n.language, { dateStyle: "long", timeZone: "UTC" }).format(new Date(`${volume.date}T00:00:00Z`));
  }
  if (volume.year) return String(volume.year);
  if (volume.date) return volume.date.slice(0, 4);
  return null;
}

export function fmtDateTime(seconds: number): string {
  return new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium", timeStyle: "short" }).format(new Date(seconds * 1000));
}

export function sourceLabel(source: string | null): string {
  if (source === "hardcover") return "Hardcover";
  if (source === "wikidata") return "Wikidata";
  return source ?? "";
}

/** Upcoming volumes first by date, unknown dates last. */
export function byReleaseDate(a: Volume, b: Volume): number {
  const da = a.date ?? (a.year ? `${a.year}-12-31` : "9999");
  const db = b.date ?? (b.year ? `${b.year}-12-31` : "9999");
  return da.localeCompare(db);
}
