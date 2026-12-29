// A reading life (docs/READING-LIFE.md): what the window asks of the Rust side, and what it counts
// itself: the stretches read in Armarius's reader, the days a book was finished, a goal met.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Count } from "./finding";
import type { Book } from "./types";

/** The shelf of the books one means to read: an ordered list, made the first time a book is put on it. */
export const TO_READ = "to-read";

export interface ReadingMonth {
  books: number;
  pages: number;
  seconds: number;
}

/** What was read in a year (`reading_year`). */
export interface ReadingYear {
  year: number;
  /** The years that have something, latest first. */
  years: number[];
  /** Twelve. */
  months: ReadingMonth[];
  /** The books finished that year, in order; twice, one finished twice. */
  books: { id: number; on: string }[];
  /** Read, with no day known. */
  undated: number;
  authors: Count[];
  tags: Count[];
  languages: Count[];
  /** How many books at each half star: ten numbers. */
  ratings: number[];
}

/** The user's own goals: each a number, or none. */
export interface Goals {
  booksAYear: number | null;
  minutesAWeek: number | null;
  pagesAWeek: number | null;
}
export const NO_GOALS: Goals = { booksAYear: null, minutesAWeek: null, pagesAWeek: null };

/** Where they are: this year's books, this week's minutes and pages. */
export interface GoalsNow {
  books: number;
  minutes: number;
  pages: number;
}

/** A stretch read in the reader, as `reading_note` takes it. */
export interface Stretch {
  /** The part of the book, 0 to 1, it began and ended at. */
  from: number;
  to: number;
  seconds: number;
  pages: number;
}

export const setAside = (id: number, aside: boolean) => invoke<Book>("book_set_aside", { id, aside });
export const setFinished = (id: number, days: string[]) => invoke<Book>("book_finished", { id, days });
/** In stars, from 0.5 to 5; null takes the rating away. */
export const rateBook = (id: number, rating: number | null) => invoke<Book>("book_rate", { id, rating });
export const readingYear = (year: number | null) => invoke<ReadingYear>("reading_year", { year });

// ---------------------------------------------------------------- The days

/** A day as the cards write it, in this computer's own time. */
export function dayOf(date: Date): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}
export const today = () => dayOf(new Date());

/** A day in words ("14 March 2026"); as it is written, when it is none. */
export function dayText(day: string, language: string, style: "long" | "short" = "long"): string {
  const [year, month, date] = day.split("-").map(Number);
  if (!year || !month || !date) return day;
  // (built from its numbers: read as a moment, a day would be the one before, west of Greenwich)
  return new Intl.DateTimeFormat(language, style === "long" ? { dateStyle: "long" } : { day: "numeric", month: "short" }).format(new Date(year, month - 1, date));
}

/** The days a book was finished once one is said: `written`, noted for it already, gives way to `chosen`. */
export function daysWith(days: readonly string[], written: string | null, chosen: string | null): string[] {
  const at = written === null ? -1 : days.lastIndexOf(written);
  const left = days.filter((_, i) => i !== at);
  return chosen === null || left.includes(chosen) ? left : [...left, chosen].sort();
}

// ---------------------------------------------------------------- The stretches read

/** With no page turned for that long, nobody is counted as reading. */
export const RESTS_AFTER = 120_000;
/** A stretch shorter than that is leafing through (the Rust side keeps none either). */
const SHORTEST = 20;
/** A long stretch is noted by pieces: a window closed all at once loses minutes, not an evening. */
const NOTED_EVERY = 600_000;
/** More pages than that at once, or as many back, is a jump (the contents, the slider), not a page turned. */
const TURNED_AT_MOST = 8;

/**
 * The time and the pages read in a book open in the reader. Time counts while the book is shown and
 * a page was turned in the last two minutes: from one page turned to the next, two minutes at most.
 * Pages are the part gone through, times the book's pages; a jump is not reading.
 */
export class Reading {
  private now: { from: number; to: number; last: number; total: number; since: number; ms: number; turned: boolean } | null = null;
  constructor(private readonly note: (stretch: Stretch) => void) {}

  /** The book is shown, at this part of it. */
  shown(at: number, total: number, when: number) {
    if (!this.now) this.begin(at, total, when, false);
  }

  /** The page shown changed. */
  moved(at: number, total: number, when: number) {
    const now = this.now;
    if (!now) return;
    if (total > 0) now.total = total;
    if (at === now.last) return;
    const jumped = Math.abs(at - now.last) * now.total > TURNED_AT_MOST;
    if (jumped) {
      this.hidden(when);
      this.begin(at, total, when, false);
      return;
    }
    if (when - now.since > RESTS_AFTER) {
      this.hidden(when);
      this.begin(now.last, now.total, when, true);
    }
    const open = this.now!;
    open.ms += when - open.since;
    open.since = when;
    open.last = at;
    open.to = Math.max(open.to, at);
    open.turned = true;
    if (open.ms >= NOTED_EVERY) {
      this.hidden(when);
      this.begin(at, open.total, when, true);
    }
  }

  /** Nobody turned a page for a while: what was read is noted now, the next page begins another stretch. */
  rested(when: number) {
    const now = this.now;
    if (!now?.turned) return;
    this.hidden(when);
    this.begin(now.last, now.total, when, false);
  }

  /** The book is hidden, or closed: what was read of it is noted. */
  hidden(when: number) {
    const now = this.now;
    this.now = null;
    if (!now?.turned) return;
    const seconds = Math.round((now.ms + Math.min(when - now.since, RESTS_AFTER)) / 1000);
    if (seconds < SHORTEST) return;
    this.note({ from: now.from, to: now.to, seconds, pages: Math.round((now.to - now.from) * now.total) });
  }

  private begin(at: number, total: number, when: number, turned: boolean) {
    this.now = { from: at, to: at, last: at, total, since: when, ms: 0, turned };
  }
}

const noted = new Set<() => void>();
/** Notes a stretch read; `book` is the key its place is kept under (`readingKey`). */
export async function noteStretch(book: string, stretch: Stretch): Promise<void> {
  await invoke("reading_note", { book, stretch });
  for (const tell of noted) tell();
}

// ---------------------------------------------------------------- The goals

export type GoalKind = "Books" | "Minutes" | "Pages";
/** Each goal, as it is kept, and where it is. */
export const GOALS: readonly { kind: GoalKind; goal: keyof Goals; now: keyof GoalsNow }[] = [
  { kind: "Books", goal: "booksAYear", now: "books" },
  { kind: "Minutes", goal: "minutesAWeek", now: "minutes" },
  { kind: "Pages", goal: "pagesAWeek", now: "pages" },
];

/** The year, or the Monday of the week, a goal is counted from: one met is said once in it. */
export function periodOf(kind: GoalKind, when: Date): string {
  if (kind === "Books") return String(when.getFullYear());
  return dayOf(new Date(when.getFullYear(), when.getMonth(), when.getDate() - ((when.getDay() + 6) % 7)));
}

const SAID = "armarius.goals.said";
/** The goals said since the window opened: their sentence stays while the page shows them. */
const saidNow = new Set<string>();

/**
 * Whether the kind sentence of a goal met is to be shown: the first time it is seen met in its year
 * or its week, and for as long as this window stays open. Kept on this device.
 */
export function kindly(kind: GoalKind, goal: number, when = new Date()): boolean {
  const mark = `${kind}:${periodOf(kind, when)}:${goal}`;
  if (saidNow.has(mark)) return true;
  let kept: string[] = [];
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(SAID) ?? "[]");
    if (Array.isArray(raw)) kept = raw.filter((one) => typeof one === "string");
  } catch {
    // (unreadable: said once more, at worst)
  }
  if (kept.includes(mark)) return false;
  saidNow.add(mark);
  try {
    localStorage.setItem(SAID, JSON.stringify([...kept, mark].slice(-12)));
  } catch {
    // (not kept: said again the next time)
  }
  return true;
}

/** The goals and where they are, asked again when `stamp` changes and when a stretch was read; null until known. */
export function useGoals(stamp: unknown): { goals: Goals; now: GoalsNow | null; keep: (goals: Goals) => Promise<void> } | null {
  const [goals, setGoals] = useState<Goals | null>(null);
  const [now, setNow] = useState<GoalsNow | null>(null);
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    const again = () => setTurn((n) => n + 1);
    noted.add(again);
    return () => void noted.delete(again);
  }, []);
  useEffect(() => {
    let gone = false;
    invoke<Goals>("goals")
      .then(async (found) => {
        if (gone) return;
        setGoals(found);
        const where = GOALS.some(({ goal }) => found[goal]) ? await invoke<GoalsNow>("goals_now") : null;
        if (!gone) setNow(where);
      })
      // (a line of the home page: what is wrong with the goals is said where they are set)
      .catch((e) => console.error("the goals", e));
    return () => {
      gone = true;
    };
  }, [stamp, turn]);
  if (!goals) return null;
  return {
    goals,
    now,
    keep: async (next) => {
      setGoals(await invoke<Goals>("set_goals", { goals: next }));
      setTurn((n) => n + 1);
    },
  };
}

/** A time read, in words: "3 hr 20 min"; under an hour, its minutes alone. */
export function timeText(seconds: number, language: string): string {
  const minutes = Math.round(seconds / 60);
  const say = (n: number, unit: "hour" | "minute") => new Intl.NumberFormat(language, { style: "unit", unit, unitDisplay: "short" }).format(n);
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  return hours ? [say(hours, "hour"), rest ? say(rest, "minute") : ""].filter(Boolean).join(" ") : say(rest, "minute");
}
