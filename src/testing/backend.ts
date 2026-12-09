// A stand-in for Armarius's Rust side, for the tests of the interface: a small library of books
// made up here, answered through Tauri's own test double (`mockIPC`), so that the window is
// drawn and used as it is in the application, with nothing of it replaced.
//
// It answers what the window asks when it opens and when the tests use it; every command asked
// is noted, so a test can say what was asked and what was not. A test changes one answer with
// `answer` (a slower search, a failure), and sends an event as the Rust side does with `emit`.
// The questions of version 0.7 (`library_ask`, `library_lines`, `library_series`,
// `library_authors`, `library_numbers`) are answered as `questions.ts` answers them, in the
// index's orders: what is tested here is the window, not the index.
//
// No command sends the window every book (session 26 of the audit): `get_library` says how many
// there are, and a command that once sent them all (`library_find`) is refused and noted in
// `wholeAsked`, which every test of the window finds empty.

import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import { emit as send } from "@tauri-apps/api/event";
import { facetsLocally, findLocally, type Shelf, type ShelfSearch } from "../finding";
import type { Book, LibraryView } from "../types";
import type { KnownReader } from "../readers";
import { askedBytes, askLocally, authorsLocally, linesLocally, seriesLocally, type GroupQuestion, type Question } from "../questions";

export interface Call {
  cmd: string;
  args: Record<string, unknown>;
}

type Answer = (args: Record<string, unknown>) => unknown;

/** The commands that sent the window every book, before session 26 of the audit: none is answered. */
export const WHOLE_LIBRARY = ["library_find", "library_books"];

/** The stand-ins put in place since the last `takeInstalled`: a test file checks none was asked for every book. */
const installed: Backend[] = [];
export function takeInstalled(): Backend[] {
  return installed.splice(0);
}

/** Four authors, two series, a few tags and two languages; some books read. */
export function madeUpBooks(count = 24): Book[] {
  const authors = ["Ada Lark", "Bruno Vale", "Clara Moss", "Dmitri Ash"];
  const series = ["The Salt Roads", "Lanterns"];
  const tags = ["fantasy", "history", "poetry", "mystery"];
  return Array.from({ length: count }, (_, n) => {
    const id = n + 1;
    const inSeries = n % 3 === 0 ? series[n % 2] : null;
    return {
      id,
      title: `Book ${String(id).padStart(3, "0")}`,
      sort: `Book ${String(id).padStart(3, "0")}`,
      authors: [authors[n % authors.length]],
      authorSort: authors[n % authors.length],
      series: inSeries,
      seriesIndex: inSeries ? Math.floor(n / 3) + 1 : 1,
      customSeries: [],
      tags: [tags[n % tags.length]],
      languages: [n % 5 === 0 ? "fra" : "eng"],
      formats: ["EPUB"],
      pubdate: `${1990 + (n % 30)}-01-01T00:00:00+00:00`,
      added: `2026-${String((n % 11) + 1).padStart(2, "0")}-01T00:00:00+00:00`,
      rating: null,
      hasCover: true,
      // (a library folder names each cover's thumbnail after the book's card)
      thumb: `thumb-${id}.jpg`,
      hasComments: false,
      path: `${authors[n % authors.length]}/Book ${id}`,
      uuid: `uuid-${id}`,
      read: n % 4 === 0 ? "read" : undefined,
    };
  });
}

export class Backend {
  books: Book[];
  shelves: Shelf[] = [];
  /** The e-readers the library knows (`readers_known`), none unless a test gives some. */
  readers: KnownReader[] = [];
  /** The library is on a disk without a recycle bin: what is removed goes to the library's bin. */
  noRecycleBin = false;
  readonly calls: Call[] = [];
  /** The commands asked that would send every book (`WHOLE_LIBRARY`): none, in a window that works. */
  readonly wholeAsked: string[] = [];
  private answers = new Map<string, Answer>();

  constructor(books: Book[] = madeUpBooks()) {
    this.books = books;
  }

  /** What the window is sent when it asks for the library. */
  view(): LibraryView {
    return { folder: "D:/Books", folderReachable: true, importedAt: 1, thumbsDir: "D:/Data/thumbs", books: this.books.length, loadMs: 1 };
  }

  /** Replaces the answer to one command. */
  answer(cmd: string, answer: Answer): this {
    this.answers.set(cmd, answer);
    return this;
  }

  /**
   * Holds every answer to a command until the function returned is called: the answers then come,
   * in the order asked, and the command answers at once again.
   */
  hold(cmd: string): () => Promise<void> {
    const held: (() => void)[] = [];
    let holding = true;
    const own = this.answers.get(cmd) ?? ((args: Record<string, unknown>) => this.ownAnswer(cmd, args));
    this.answers.set(cmd, (args) => (holding ? new Promise((done) => held.push(() => done(own(args)))) : own(args)));
    return async () => {
      holding = false;
      for (const release of held.splice(0)) release();
      // (the window takes the answers in)
      await new Promise((settled) => setTimeout(settled, 0));
    };
  }

  /** The arguments of every time a command was asked. */
  asked(cmd: string): Record<string, unknown>[] {
    return this.calls.filter((call) => call.cmd === cmd).map((call) => call.args);
  }

  /** Sends an event to the window, as the Rust side does. */
  emit(event: string, payload: unknown): Promise<void> {
    return send(event, payload);
  }

  private shelfShown(shelf: Shelf): Shelf {
    return shelf.search ? { ...shelf, books: findLocally(this.books, shelf.search.query, shelf.search.filters) } : { ...shelf, books: [...shelf.books] };
  }

  private book(id: unknown): Book {
    const book = this.books.find((b) => b.id === Number(id));
    if (!book) throw { code: "bookNotInLibrary", detail: String(id) };
    return book;
  }

  private ownAnswer(cmd: string, args: Record<string, unknown>): unknown {
    switch (cmd) {
      case "get_library":
        return this.view();
      case "app_info":
        return { version: "0.4.0", updates: false };
      case "plugin:updater|check":
        return null;
      case "get_releases":
        return { units: {}, lastRun: null };
      case "get_settings":
        return {
          keysInVault: true,
          hasGoogleBooksKey: false,
          hasHardcoverToken: false,
          hardcoverTokenFromEnv: false,
          hardcoverKeySaved: false,
          hardcoverSignIn: true,
          hardcoverSignedIn: false,
          hardcoverAccount: null,
          hardcoverSignInEnded: false,
          watchFrequency: "weekly",
          preferredStore: null,
        };
      case "readers_known":
        return [...this.readers];
      case "opened_files":
      case "sort_batches":
      case "devices":
      case "devices_stuck":
      case "devices_other":
      case "device_profiles":
        return [];
      case "reading_memory":
        return {};
      case "enhance_queue":
        return { running: [], waiting: [], done: [], failed: [], asked: 0, finished: 0 };
      case "library_numbers": {
        const wanted = new Set((args.uuids as string[]) ?? []);
        return this.books.flatMap((b) => (b.uuid && wanted.has(b.uuid) ? [[b.uuid, b.id]] : []));
      }
      case "library_facets":
        return facetsLocally(this.books);
      case "library_ask":
        return askedBytes(askLocally(this.books, this.readers, args.question as Question));
      case "library_lines":
        return linesLocally(this.books, this.readers, (args.ids as number[]) ?? []);
      case "library_series":
        return seriesLocally(this.books, args.question as GroupQuestion);
      case "library_authors":
        return authorsLocally(this.books, args.question as GroupQuestion);
      case "shelves":
        return this.shelves.map((shelf) => this.shelfShown(shelf));
      case "shelf_create": {
        const shelf: Shelf = {
          id: `shelf-${this.shelves.length + 1}`,
          name: String(args.name),
          search: (args.search as ShelfSearch | null) ?? null,
          pinned: true,
          books: [...((args.books as number[] | undefined) ?? [])],
          created: "2026-12-04T00:00:00Z",
        };
        this.shelves.push(shelf);
        return this.shelfShown(shelf);
      }
      case "shelf_put": {
        const shelf = this.shelves.find((s) => s.id === args.id);
        if (!shelf) throw { code: "shelfMissing", detail: "" };
        const books = (args.books as number[]) ?? [];
        shelf.books = args.on ? [...shelf.books, ...books.filter((id) => !shelf.books.includes(id))] : shelf.books.filter((id) => !books.includes(id));
        return this.shelfShown(shelf);
      }
      case "shelf_change": {
        const shelf = this.shelves.find((s) => s.id === args.id);
        if (!shelf) throw { code: "shelfMissing", detail: "" };
        const change = (args.change ?? {}) as { search?: ShelfSearch };
        if (change.search && shelf.search) shelf.search = change.search;
        return this.shelfShown(shelf);
      }
      case "book_details": {
        const book = this.book(args.id);
        return {
          book,
          description: null,
          publisher: null,
          identifiers: {},
          files: [{ name: `${book.title}.epub`, format: "EPUB", size: 1e6 }],
          sources: {},
          history: 0,
          folder: `D:/Books/${book.path}`,
        };
      }
      case "book_own_covers":
        return { cover: { w: 600, h: 900 }, spares: [] };
      case "convert_offers":
        return [];
      case "book_cover":
        return new ArrayBuffer(0);
      case "book_enhance_status":
        return { supported: false, installed: false, downloadBytes: 0, cover: { w: 600, h: 900 }, small: false, blurry: false };
      case "book_set_read": {
        const book = this.book(args.id);
        const changed: Book = { ...book, read: args.read ? "read" : undefined };
        this.books = this.books.map((b) => (b.id === book.id ? changed : b));
        return changed;
      }
      case "books_to_each": {
        const chosen = new Set((args.books as { id: number }[]).map((b) => b.id));
        const changed: Book[] = [];
        const removed: number[] = [];
        this.books = this.books.flatMap((book) => {
          if (!chosen.has(book.id)) return [book];
          if (args.what === "remove") {
            removed.push(book.id);
            return [];
          }
          const now: Book = { ...book, read: args.what === "read" ? "read" : undefined };
          changed.push(now);
          return [now];
        });
        return { changed, removed, libraryBin: this.noRecycleBin ? removed : [], failed: [], stopped: false };
      }
      case "check_releases":
      case "cancel_releases":
        return false;
    }
    return null;
  }

  /** Puts this stand-in in place of Tauri, for the test that runs. */
  install(): this {
    installed.push(this);
    mockConvertFileSrc("windows");
    mockIPC(
      (cmd, payload) => {
        const args = (payload ?? {}) as Record<string, unknown>;
        this.calls.push({ cmd, args });
        if (WHOLE_LIBRARY.includes(cmd)) {
          this.wholeAsked.push(cmd);
          throw { code: "internal", detail: `${cmd}: the window is sent no command's every book` };
        }
        const own = this.answers.get(cmd);
        return own ? own(args) : this.ownAnswer(cmd, args);
      },
      { shouldMockEvents: true },
    );
    return this;
  }
}
