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

export function sourceLabel(source: string | null): string {
  if (source === "hardcover") return "Hardcover";
  if (source === "isfdb") return "ISFDB";
  if (source === "wikidata") return "Wikidata";
  return source ?? "";
}

/** Upcoming volumes first by date, unknown dates last. */
export function byReleaseDate(a: Volume, b: Volume): number {
  const key = (v: Volume) => (releaseTime(v) !== null ? v.date!.slice(0, 10) : v.year ? `${v.year}-12-31` : "9999");
  const da = key(a);
  const db = key(b);
  return da.localeCompare(db);
}
