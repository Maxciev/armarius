// A reading life answered without the Rust side (docs/READING-LIFE.md, "The contract between the
// Rust and the window"): one stand-in for the two that hold books of their own, the tests'
// (`testing/backend.ts`) and the browser's (`devMock.ts`).

import type { Shelf } from "./finding";
import { NO_GOALS, TO_READ, dayOf, periodOf, today, type Goals, type ReadingYear, type Stretch } from "./readingLife";
import type { Count } from "./finding";
import type { Book, ReadingFound } from "./types";

const refused = (code: string, detail = "") => ({ code, detail });

/** The books and the shelves of the one that answers. */
export interface HeldBooks {
  books: () => Book[];
  put: (book: Book) => void;
  shelves: () => Shelf[];
}

interface Noted extends Stretch {
  /** The day it was read. */
  on: string;
}

const isDay = (day: string) => /^\d{4}-\d{2}-\d{2}$/.test(day) && dayOf(new Date(`${day}T12:00:00`)) === day;

/** The ten most read, the most first, then by name. */
function most(books: readonly Book[], of: (book: Book) => string[]): Count[] {
  const counts = new Map<string, number>();
  for (const book of books) for (const value of new Set(of(book))) counts.set(value, (counts.get(value) ?? 0) + 1);
  return [...counts]
    .map(([value, n]) => ({ value, books: n }))
    .sort((a, b) => b.books - a.books || a.value.localeCompare(b.value))
    .slice(0, 10);
}

export class LifeStandIn {
  private days = new Map<number, string[]>();
  /** The books begun before they were set aside. */
  private begun = new Set<number>();
  goals: Goals = NO_GOALS;
  readonly stretches: Noted[] = [];

  constructor(private readonly held: HeldBooks) {}

  /** What a gesture taken back puts back. */
  kept() {
    return { days: new Map(this.days), begun: new Set(this.begun) };
  }
  restore(kept: ReturnType<LifeStandIn["kept"]>) {
    this.days = new Map(kept.days);
    this.begun = new Set(kept.begun);
  }

  /** All one person said, when another takes the window (`peopleLocally.ts`); null: nothing yet. */
  whole() {
    return { ...this.kept(), goals: this.goals, stretches: [...this.stretches], toRead: [...(this.held.shelves().find((s) => s.id === TO_READ)?.books ?? [])] };
  }
  become(said: ReturnType<LifeStandIn["whole"]> | null) {
    this.restore(said ?? { days: new Map(), begun: new Set() });
    this.goals = said?.goals ?? NO_GOALS;
    this.stretches.splice(0, this.stretches.length, ...(said?.stretches ?? []));
    const shelf = this.held.shelves().find((s) => s.id === TO_READ);
    if (shelf || said?.toRead.length) (shelf ?? this.toRead()).books = [...(said?.toRead ?? [])];
  }

  finished(id: number): string[] {
    return this.days.get(id) ?? [];
  }

  private book(id: unknown): Book {
    const book = this.held.books().find((b) => b.id === Number(id));
    if (!book) throw refused("bookNotInLibrary", String(id));
    return book;
  }
  private put(book: Book): Book {
    const last = this.finished(book.id).slice(-1)[0];
    const { finished: _was, ...rest } = book;
    const now = last ? { ...rest, finished: last } : rest;
    this.held.put(now);
    return now;
  }
  private checked(day: string): string {
    if (!isDay(day) || day > today()) throw refused("badDate", day);
    return day;
  }

  /** A book read or not (`book_set_read`, and the reader's own mark): read, it leaves "To read". */
  read(id: unknown, read: boolean, on: string | null): Book {
    const book = this.book(id);
    if (on !== null) this.checked(on);
    if (!read) {
      this.days.delete(book.id);
      const { read: _read, ...rest } = book;
      return this.put(rest);
    }
    if (on !== null && !this.finished(book.id).includes(on)) this.days.set(book.id, [...this.finished(book.id), on].sort());
    const shelf = this.held.shelves().find((s) => s.id === TO_READ);
    if (shelf) shelf.books = shelf.books.filter((one) => one !== book.id);
    return this.put({ ...book, read: "read" });
  }

  /** The shelf "To read", made when it is not there. */
  toRead(): Shelf {
    let shelf = this.held.shelves().find((s) => s.id === TO_READ);
    if (!shelf) {
      shelf = { id: TO_READ, name: "To read", kind: "toRead", search: null, pinned: true, books: [], created: "2026-12-29T00:00:00Z" };
      this.held.shelves().push(shelf);
    }
    return shelf;
  }

  /** What another service said of a book, written (`edit::bring_each`): a mark only goes forward. */
  bring(said: Pick<ReadingFound, "id" | "status" | "rating" | "finished" | "toRead" | "aside">): Book {
    let book = this.book(said.id);
    if (said.status === "read") book = this.read(book.id, true, null);
    else if (said.status && !book.read) book = this.put({ ...book, read: said.status });
    else if (said.aside) book = this.answer("book_set_aside", { id: book.id, aside: true }) as Book;
    if (said.finished.length) this.days.set(book.id, [...new Set([...this.finished(book.id), ...said.finished])].sort());
    const shelf = said.toRead && !book.read ? this.toRead() : null;
    if (shelf && !shelf.books.includes(book.id)) shelf.books.push(book.id);
    return this.put(said.rating && !book.rating ? { ...book, rating: said.rating * 2 } : book);
  }

  /** What a command does as a gesture of the journal; null when it is none of a reading life. */
  gesture(cmd: string, args: Record<string, unknown>): string | null {
    if (cmd === "book_set_aside") return args.aside ? "aside" : "notAside";
    return cmd === "book_finished" ? "finished" : cmd === "book_rate" ? "rated" : null;
  }

  /** The answer to a command of a reading life; undefined when it is none. */
  answer(cmd: string, args: Record<string, unknown> = {}): unknown {
    switch (cmd) {
      case "book_set_aside": {
        const book = this.book(args.id);
        if (args.aside) {
          if (book.read === "read" || book.read === "aside") return book;
          if (book.read === "reading") this.begun.add(book.id);
          return this.put({ ...book, read: "aside" });
        }
        if (book.read !== "aside") return book;
        const { read: _read, ...rest } = book;
        return this.put(this.begun.delete(book.id) ? { ...rest, read: "reading" } : rest);
      }
      case "book_finished": {
        const book = this.book(args.id);
        const days = [...new Set((args.days as string[]).map((day) => this.checked(day)))].sort();
        if (days.length) this.days.set(book.id, days);
        else this.days.delete(book.id);
        return this.put(book);
      }
      case "book_rate": {
        const rating = args.rating as number | null;
        return this.put({ ...this.book(args.id), rating: rating ? Math.round(rating * 2) : null });
      }
      case "shelf_order": {
        const shelf = this.held.shelves().find((s) => s.id === args.id);
        if (!shelf) throw refused("shelfMissing", String(args.id));
        if (shelf.search) throw refused("shelfSmart", shelf.name);
        // (a book not named keeps its place; one that is not on the shelf is not put on it)
        const asked = (args.books as number[]).filter((id) => shelf.books.includes(id));
        const named = new Set(asked);
        shelf.books = shelf.books.map((id) => (named.has(id) ? asked.shift()! : id));
        return { ...shelf, books: [...shelf.books] };
      }
      case "reading_note":
        this.stretches.push({ ...(args.stretch as Stretch), on: today() });
        return null;
      case "reading_year":
        return this.year((args.year as number | null) ?? new Date().getFullYear());
      case "goals":
        return this.goals;
      case "set_goals": {
        const asked = args.goals as Goals;
        this.goals = { booksAYear: asked.booksAYear || null, minutesAWeek: asked.minutesAWeek || null, pagesAWeek: asked.pagesAWeek || null };
        return this.goals;
      }
      case "goals_now": {
        const monday = periodOf("Pages", new Date());
        const week = this.stretches.filter((s) => s.on >= monday);
        return {
          books: this.year(new Date().getFullYear()).books.length,
          minutes: Math.floor(week.reduce((sum, s) => sum + s.seconds, 0) / 60),
          pages: week.reduce((sum, s) => sum + s.pages, 0),
        };
      }
    }
    return undefined;
  }

  /** Two years of reading, for a page looked at in a browser. */
  madeUp(books: readonly Book[]) {
    const now = new Date();
    const day = (ago: number) => dayOf(new Date(now.getFullYear(), now.getMonth(), now.getDate() - ago));
    books.slice(0, 26).forEach((book, i) => {
      this.read(book.id, true, day(i * i + 3 * i));
      this.put({ ...this.book(book.id), rating: [8, 10, 7, 6, 9, 8, null, 4][i % 8] });
    });
    this.days.set(books[4].id, [...this.finished(books[4].id), day(500)].sort());
    for (let ago = 0; ago < 420; ago += 1 + (ago % 3)) {
      const seconds = 900 + ((ago * 677) % 4200);
      this.stretches.push({ from: 0, to: 0, seconds, pages: Math.round(seconds / 75), on: day(ago) });
    }
    this.goals = { booksAYear: 24, minutesAWeek: 60, pagesAWeek: 400 };
    this.toRead().books.push(...books.slice(30, 34).map((book) => book.id));
    this.answer("book_set_aside", { id: books[40].id, aside: true });
  }

  private year(year: number): ReadingYear {
    const all = this.held.books();
    const books = all
      .flatMap((b) => this.finished(b.id).map((on) => ({ id: b.id, on })))
      .filter(({ on }) => on.startsWith(`${year}-`))
      .sort((a, b) => a.on.localeCompare(b.on) || a.id - b.id);
    const ids = new Set(books.map((b) => b.id));
    const read = all.filter((b) => ids.has(b.id));
    const months = Array.from({ length: 12 }, (_, n) => {
      const month = `${year}-${String(n + 1).padStart(2, "0")}`;
      const stretches = this.stretches.filter((s) => s.on.startsWith(month));
      return {
        books: books.filter(({ on }) => on.startsWith(month)).length,
        pages: stretches.reduce((sum, s) => sum + s.pages, 0),
        seconds: stretches.reduce((sum, s) => sum + s.seconds, 0),
      };
    });
    const years = new Set([...[...this.days.values()].flat(), ...this.stretches.map((s) => s.on)].map((day) => Number(day.slice(0, 4))));
    return {
      year,
      years: [...years].sort((a, b) => b - a),
      months,
      books,
      undated: all.filter((b) => b.read === "read" && !this.finished(b.id).length).length,
      authors: most(read, (b) => b.authors),
      tags: most(read, (b) => b.tags),
      languages: most(read, (b) => b.languages),
      ratings: Array.from({ length: 10 }, (_, i) => read.filter((b) => b.rating === i + 1).length),
    };
  }
}
