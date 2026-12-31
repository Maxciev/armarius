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
import { namesLocally } from "../completing";
import { facetsLocally, findLocally, type Shelf, type ShelfSearch } from "../finding";
import type { Book, BookEdit, ConnectorSettings, ConnectorState, Discovered, LibraryView, MailAccount, MailSignIn, ReaderDevice, OrganizeRules, RuleWaiting } from "../types";
import { CONNECTOR_OFF } from "../connector";
import type { KnownReader } from "../readers";
import { TextStandIn } from "../madeUpText";
import { SERVED_OFF, type Served, type ServedState } from "../served";
import { revisionOf, type BookChoice, type Decision, type ReviewBatch } from "../sorting";
import { applied, unchanged, type Change } from "../editBooks";
import type { Field } from "../ownFields";
import { FieldsStandIn } from "../ownFieldsLocally";
import { TO_READ } from "../readingLife";
import { LifeStandIn } from "../readingLifeLocally";
import { PeopleStandIn } from "../peopleLocally";
import { DictionaryStandIn } from "../dictionaryLocally";
import { NotesStandIn } from "../notesLocally";
import { notItsTurn } from "../gesturesLocally";
import {
  askedBytes,
  askLocally,
  authorsLocally,
  groupedBytes,
  groupsLocally,
  linesLocally,
  seriesLocally,
  tagsLocally,
  tagsRenamed,
  tidyName,
  type GroupQuestion,
  type Grouping,
  type Question,
} from "../questions";

export interface Call {
  cmd: string;
  args: Record<string, unknown>;
}

type Answer = (args: Record<string, unknown>) => unknown;

/** The commands that sent the window every book, before session 26 of the audit: none is answered. */
export const WHOLE_LIBRARY = ["library_find", "library_books"];

/** The stand-ins put in place since the last `takeInstalled`: a test file checks none was asked for every book. */
/** The account the Rust side saves once signed in: the address the provider says (made up), and its server. */
export function signedInAt(provider: MailSignIn): MailAccount {
  const [address, host, port, security] =
    provider === "google" ? (["someone@gmail.com", "smtp.gmail.com", 465, "tls"] as const) : (["someone@outlook.com", "smtp-mail.outlook.com", 587, "starttls"] as const);
  return { address, host, port, security, username: address, signIn: provider };
}

/** What a Kindle takes by mail, as the Rust side says it (held to it by `questions.test.ts`). */
export const BY_MAIL = ["EPUB", "PDF", "TXT", "RTF", "HTML"];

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
      seriesIndex: inSeries ? Math.floor(n / 3) + 1 : null,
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

/**
 * The batch the sources would make of `books` (`sort_collect`): each proposed as it is, but for a
 * title of 120 letters and a series numbered 12.5, which "My choice" must show whole.
 */
export function madeUpBatch(name: string, books: Book[]): ReviewBatch {
  const longTitle = (title: string) => `${title}: ${"Imperial Guard of the Long Night ".repeat(4)}`.slice(0, 120);
  return {
    id: "batch-1",
    name,
    source: "app",
    openedAt: 1,
    libraryIds: true,
    batch: {
      minCoverHeight: 0,
      cycleColumn: null,
      books: books.map((b) => ({
        id: b.id,
        path: b.path,
        current: {
          title: b.title,
          authors: b.authors,
          series: b.series,
          seriesIndex: b.series ? b.seriesIndex : null,
          pubdate: b.pubdate,
          commentsLen: 0,
          cover: null,
          formats: b.formats,
          tags: b.tags,
          languages: b.languages,
        },
        tagsReplace: false,
        kind: null,
        wookieepedia: null,
        wookLinks: [],
        proposed: { title: longTitle(b.title), authors: b.authors, series: "The Salt Roads", seriesIndex: 12.5, pubdate: b.pubdate, commentsHtml: null, languages: b.languages },
        sources: {},
        flags: [],
        notes: [],
        covers: [],
        coverRecommended: null,
        titleQuestion: null,
      })),
    },
    choices: {},
  };
}

/**
 * The order an assistant proposes for `books` (`sort_order`): a saga "Pern" of two sub-series, each
 * book at its rank, as two lists have it (one numbers the whole, one each sub-series) and a third
 * without numbers. A test moves a place in a list, or what a book has now.
 */
export function madeUpOrder(books: Book[]): ReviewBatch {
  const batch = madeUpBatch("Pern", books);
  const half = Math.ceil(books.length / 2);
  batch.kind = "order";
  batch.order = {
    name: "Pern",
    field: "cycle",
    numbers: "published",
    read: ["ISFDB", "https://books.example/pern"],
    lists: [
      { source: "isfdb", name: "Pern", numbers: "published", works: 40 },
      { source: "hardcover", name: "Pern", numbers: "listed", works: 24 },
      { source: "wikidata", name: "Pern", numbers: "none", works: 31 },
    ],
  };
  batch.batch.books.forEach((d, n) => {
    const part = n < half ? "Dragonriders" : "Harpers";
    const inPart = (n % half) + 1;
    const why = [{ code: "assistant", params: { reason: `Why ${d.current.title}.` } }];
    // (the card alone was read: every other field is as it was)
    d.proposed = { ...d.proposed, title: d.current.title, series: part, seriesIndex: inPart, cycle: "Pern", cycleIndex: n + 1 };
    d.sources = { series: why, seriesIndex: why, cycle: why, cycleIndex: why };
    d.flags = [{ code: "aiPlacement", params: { note: `Why ${d.current.title}.` } }];
    d.places = [
      { source: "isfdb", name: "Pern", place: inPart, part },
      // (it counts works the library does not have)
      { source: "hardcover", name: "Pern", place: (n + 1) * 3 },
      { source: "wikidata", name: "Pern", place: null },
    ];
  });
  return batch;
}

/** What the books and the shelves were, before or after a gesture. */
interface Snapshot {
  books: Book[];
  shelves: Shelf[];
  fields: Field[];
  life: ReturnType<LifeStandIn["kept"]>;
}

/** A gesture of the journal, as this stand-in keeps it. */
export interface Gesture {
  number: number;
  what: { kind: string; count: number; name: string };
  ids: number[];
  before: Snapshot;
  after: Snapshot;
  done: boolean;
  /** Its turn among those taken back: the highest is the last one. */
  backAs: number;
}

export class Backend {
  books: Book[];
  shelves: Shelf[] = [];
  /** The e-readers the library knows (`readers_known`), none unless a test gives some. */
  readers: KnownReader[] = [];
  /** The e-readers plugged in (`devices`), none unless a test plugs one in. */
  plugged: ReaderDevice[] = [];
  /** The mail account books are sent from, and whether its password is kept: none unless a test gives one. */
  mail: MailAccount | null = null;
  hasMailPassword = false;
  /** Whether the leave given by signing in is kept, and the providers the build can sign in at: a build that cannot, unless a test says so. */
  hasMailSession = false;
  /** False: the provider no longer takes the leave, which is found out when it is next used. */
  leaveTaken = true;
  mailSignIns: MailSignIn[] = [];
  /** The connector for an assistant (docs/CONNECTOR.md): off, as it is until turned on. */
  connector: ConnectorSettings = CONNECTOR_OFF;
  /** Who is connected to it and what was asked today: nobody and nothing unless a test gives some. */
  connected: Pick<ConnectorState, "hosts" | "calls"> = { hosts: [], calls: [] };
  /** The library given to the house (docs/NETWORK.md): off and without a password, as it is until turned on. */
  served: Served = SERVED_OFF;
  hasServedPassword = false;
  /** The reader's dictionary: off, as it comes. */
  dictionary = new DictionaryStandIn();
  /** Why the server does not listen though it is on, and who called today: no reason and nobody unless a test says so. */
  servedFailed: string | null = null;
  servedToday: ServedState["today"] = [];
  servedWaited: string[] = [];
  /** "You might like": what an assistant proposed; nothing unless a test gives some. */
  discovered: Discovered = { checking: 0, suggestions: [] };
  /** The text's index (docs/TEXT.md): off, as it is until turned on; a test says how far it is (`read`). */
  /** The user's key or sign-in lets their shelves at Hardcover be asked for. */
  hardcoverShelves = false;
  readonly text = new TextStandIn((index) => void this.emit("text-index", index));
  /** The library is on a disk without a recycle bin: what is removed goes to the library's bin. */
  noRecycleBin = false;
  /** The covers each book keeps in reserve (their names), none unless a test gives some. */
  spares = new Map<number, string[]>();
  /** The batch the sources made last (`sort_collect`), with the choices made in it. */
  batch: ReviewBatch | null = null;
  /** The user's rules, and those an assistant proposed: none unless a test gives some. */
  rules: OrganizeRules = { seriesAliases: {}, tagsProtected: [] };
  rulesWaiting: RuleWaiting[] = [];
  /** The covers of the library that are not in high definition (`enhance_small_covers`): none unless a test gives some. */
  smallCovers: number[] = [];
  /** The library's own fields and calibre's columns: none unless a test gives some. */
  readonly own = new FieldsStandIn();
  readonly life = new LifeStandIn({
    books: () => this.books,
    put: (book) => {
      this.books = this.books.map((b) => (b.id === book.id ? book : b));
    },
    shelves: () => this.shelves,
  });
  /** The people of the library: one, unless a test adds some. */
  readonly people = new PeopleStandIn({
    books: () => this.books,
    put: (book) => {
      this.books = this.books.map((b) => (b.id === book.id ? book : b));
    },
    life: this.life,
    readers: () => this.readers,
    putReader: (key, change) => void this.changeReader(key, change),
  });
  /** This computer's name; "Desk" is the system's. */
  computer = "Desk";
  /** The highlights, notes and bookmarks (docs/READER.md); `notes.on` false: not known to the program. */
  readonly notes = new NotesStandIn();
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

  /** The settings as `get_settings` gives them, for a test that changes some. */
  settings(): unknown {
    return this.ownAnswer("get_settings", {});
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

  /**
   * An assistant's words change one book of the batch, as `sort_propose` does: one more revision,
   * a book already accepted to check again, and the window told.
   */
  assistantSays(book: number, change: (d: Decision) => void): Promise<void> {
    const batch = this.batch!;
    const key = String(book);
    const books = batch.batch.books.map((d) => (d.id === book ? structuredClone(d) : d));
    change(books.find((d) => d.id === book)!);
    const choice = batch.choices[key];
    this.batch = {
      ...batch,
      batch: { ...batch.batch, books },
      choices: choice?.status === "validated" ? { ...batch.choices, [key]: { ...choice, status: "pending" } } : batch.choices,
      revisions: { ...batch.revisions, [key]: revisionOf(batch, book) + 1 },
    };
    return this.emit("sort-batch-changed", [batch.id, book]);
  }

  private shelfShown(shelf: Shelf): Shelf {
    return shelf.search ? { ...shelf, books: findLocally(this.books, shelf.search.query, shelf.search.filters, [], Date.now(), this.own.answers()) } : { ...shelf, books: [...shelf.books] };
  }

  private book(id: unknown): Book {
    const book = this.books.find((b) => b.id === Number(id));
    if (!book) throw { code: "bookNotInLibrary", detail: String(id) };
    return book;
  }

  private reader(key: unknown): KnownReader {
    const reader = this.readers.find((r) => r.key === key);
    if (!reader) throw { code: "notFound", detail: String(key) };
    return reader;
  }

  /** Changes what is kept of one reader. */
  private changeReader(key: unknown, change: Partial<KnownReader>): null {
    const changed = { ...this.reader(key), ...change };
    this.readers = this.readers.map((r) => (r.key === key ? changed : r));
    return null;
  }

  /** What the mail account lacks to send, thrown as the Rust side answers it. A leave lost is lost from then on. */
  private mailReady(): void {
    if (!this.mail) throw { code: "mailNoAccount", detail: "" };
    if (this.mail.signIn && !this.leaveTaken) this.hasMailSession = false;
    if (this.mail.signIn && !this.hasMailSession) throw { code: "mailSignInLost", detail: "invalid_grant" };
    if (!this.mail.signIn && !this.hasMailPassword) throw { code: "mailNoPassword", detail: this.mail.address };
  }

  private ownAnswer(cmd: string, args: Record<string, unknown>): unknown {
    if (this.text.answers(cmd)) return structuredClone(this.text.answer(cmd, args, this.books));
    if (this.notes.answers(cmd)) return this.notes.answer(cmd, args, this.books);
    // (the library's own fields, docs/OWN-FIELDS.md)
    const ofFields = this.own.answer(cmd, args, this.books);
    if (ofFields) {
      const changed = new Map(ofFields.changed?.map((b) => [b.id, b]));
      if (changed.size) this.books = this.books.map((b) => changed.get(b.id) ?? b);
      return ofFields.said;
    }
    const ofPeople = this.people.answer(cmd, args);
    if (cmd === "set_person") {
      void this.emit("library-changed", { whole: true });
      return this.ownAnswer("get_settings", {});
    }
    if (ofPeople !== undefined) return ofPeople;
    switch (cmd) {
      case "set_computer_name":
        this.computer = String(args.name).trim() || "Desk";
        return { id: "0123456789abcdef", name: this.computer };
      case "computer":
        return { id: "0123456789abcdef", name: this.computer };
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
          hardcoverShelves: this.hardcoverShelves,
          hardcoverSignInEnded: false,
          watchFrequency: "weekly",
          preferredStore: null,
          dictionary: this.dictionary.on,
          mail: this.mail,
          hasMailPassword: this.hasMailPassword,
          hasMailSession: this.hasMailSession,
          mailSignIns: [...this.mailSignIns],
          connector: this.connector,
          served: this.served,
          hasServedPassword: this.hasServedPassword,
          person: this.people.person,
        };
      // the connector for an assistant (docs/CONNECTOR.md, "Between the Rust and the window")
      case "set_dictionary":
        this.dictionary.on = !!args.on;
        return this.ownAnswer("get_settings", {});
      case "define":
        return this.dictionary.define(String(args.word), String(args.language));
      case "set_connector":
        this.connector = args.connector as ConnectorSettings;
        return this.ownAnswer("get_settings", {});
      case "connector_state":
        return { listening: this.connector.on, hosts: this.connector.on ? [...this.connected.hosts] : [], calls: [...this.connected.calls] } satisfies ConnectorState;
      case "discover_not_for_me":
        this.discovered = { ...this.discovered, suggestions: this.discovered.suggestions.filter((s) => s.id !== args.id) };
        return structuredClone(this.discovered);
      case "discover_forget":
        this.discovered = { ...this.discovered, suggestions: [] };
        return structuredClone(this.discovered);
      case "discover_list":
        return structuredClone(this.discovered);
      case "connector_host":
        return {
          command: "C:\\Armarius\\Armarius.exe",
          args: ["--mcp"],
          file: args.kind === "claudeDesktop" ? "C:\\Settings\\claude_desktop_config.json" : null,
          text: `paste for ${String(args.kind)}`,
          bundle: args.kind === "claudeDesktop",
          fleeting: false,
        };
      case "connector_bundle":
        return args.path;
      case "connector_listening":
        return [];
      case "connector_answer":
        return null;
      // the library given to the house (docs/NETWORK.md, "The contract"): the password is kept, never given back
      case "set_served": {
        const { served, password } = args as { served: Served; password: string | null };
        if (served.on && !password && !this.hasServedPassword) throw { code: "servedNoPassword", detail: "" };
        if (password && [...password.trim()].length < 8) throw { code: "servedPasswordShort", detail: "8" };
        this.served = served;
        this.hasServedPassword ||= !!password;
        return this.ownAnswer("get_settings", {});
      }
      case "served_here":
        this.servedFailed = null;
        return this.ownAnswer("served_state", {});
      case "served_state": {
        const listening = this.served.on && !this.servedFailed;
        const hosts = this.served.reach === "network" ? ["192.168.1.20", "10.0.0.7"] : ["127.0.0.1"];
        return {
          listening,
          failed: this.served.on ? this.servedFailed : null,
          addresses: listening ? hosts.map((host) => `http://${host}:${this.served.port}`) : [],
          today: structuredClone(this.servedToday),
          waited: [...this.servedWaited],
        } satisfies ServedState;
      }
      // books sent by mail (docs/MAIL.md): the password is kept, never given back
      case "set_mail_account":
        // (an account saved this way is one with a password, whatever `signIn` it is given with)
        this.mail = args.account ? { ...(args.account as MailAccount), signIn: null } : null;
        this.hasMailPassword = !!this.mail && (!!args.password || this.hasMailPassword);
        this.hasMailSession = false;
        return this.ownAnswer("get_settings", {});
      // (the user said yes at once, on the provider's page: a test that waits for them holds the command)
      case "mail_sign_in": {
        const provider = args.provider as MailSignIn;
        if (!this.mailSignIns.includes(provider)) throw { code: "mailSignInUnavailable", detail: "" };
        this.mail = signedInAt(provider);
        this.hasMailPassword = false;
        this.hasMailSession = true;
        this.leaveTaken = true;
        return this.ownAnswer("get_settings", {});
      }
      case "cancel_mail_sign_in":
        return null;
      case "check_mail_account":
        this.mailReady();
        return null;
      case "mail_plans":
        return [];
      case "mail_send": {
        this.mailReady();
        const books = (args.books as number[]) ?? [];
        return { sent: books, bytes: books.length * 1e6, noFormat: [], converted: [], drawnPages: 0, failed: [], cancelled: false };
      }
      case "reader_set_address": {
        const address = args.address as string | null;
        return this.changeReader(args.key, { address, mailFormats: address ? BY_MAIL : [] });
      }
      // (as the Rust side: on, off and the address written anew need the reader plugged in)
      case "reader_sync": {
        const { key, on, shelf } = args as { key: string; on: boolean; shelf: string | null };
        const was = this.reader(key);
        if (!was.sync) throw { code: "readerNotKobo", detail: was.name };
        const shelfOnly = on && was.sync.on && shelf !== was.sync.shelf;
        const there = this.plugged.some((device) => device.key === key);
        if (on && !shelfOnly && !(this.served.on && this.served.reach === "network")) throw { code: "servedOff", detail: "" };
        if (!shelfOnly && !there && (on || was.sync.on)) throw { code: "readerNotThere", detail: was.name };
        this.changeReader(key, { sync: on ? { on, shelf, asked: was.sync.asked } : { on, shelf: null, asked: null } });
        return this.reader(key);
      }
      case "reader_add": {
        const reader: KnownReader = {
          key: `mail:${this.readers.length + 1}`,
          name: String(args.name),
          profile: String(args.profile),
          // (never plugged in)
          seenAt: "",
          books: [],
          address: String(args.address),
          mailFormats: BY_MAIL,
        };
        this.readers = [...this.readers, reader];
        return reader;
      }
      case "reader_forget":
        this.readers = this.readers.filter((r) => r.key !== args.key);
        return null;
      case "readers_known":
        return this.readers.map((reader) => (this.people.isNobodys(reader) ? { ...reader, nobodys: true } : reader));
      case "devices":
        return [...this.plugged];
      case "convert_plans":
        return [];
      case "device_send": {
        const books = (args.books as number[]) ?? [];
        return { sent: books, bytes: books.length * 1e6, noFormat: [], converted: [], drawnPages: 0, failed: [], cancelled: false };
      }
      case "convert_books": {
        // one after the other, as `convert/mod.rs` does: those that have the format are left alone
        const to = String(args.to);
        const changed: Book[] = [];
        const had: number[] = [];
        for (const { id } of args.books as { id: number }[]) {
          const book = this.book(id);
          if (book.formats.includes(to)) {
            had.push(id);
            continue;
          }
          const now: Book = { ...book, formats: [...book.formats, to] };
          this.books = this.books.map((b) => (b.id === id ? now : b));
          changed.push(now);
        }
        return { changed, had, failed: [], stopped: false };
      }
      case "opened_files":
      case "sort_batches":
      case "devices_stuck":
      case "devices_refused":
      case "devices_other":
      case "device_profiles":
        return [];
      case "reading_memory":
        return {};
      case "reading_hints":
        return { direction: null };
      case "system_fonts":
        return [];
      case "reading_save_book":
        return null;
      case "enhance_queue":
        return { running: [], waiting: [], done: [], failed: [], asked: 0, finished: 0 };
      case "library_numbers": {
        const wanted = new Set((args.uuids as string[]) ?? []);
        return this.books.flatMap((b) => (b.uuid && wanted.has(b.uuid) ? [[b.uuid, b.id]] : []));
      }
      case "library_names":
        return namesLocally(this.books, args.kind as string);
      case "library_facets":
        return facetsLocally(this.books, this.own.answers());
      case "library_ask":
        return askedBytes(askLocally(this.books, this.readers, args.question as Question, Date.now(), this.own.answers()));
      case "library_groups":
        return groupedBytes(groupsLocally(this.books, this.readers, args.question as Question, args.by as Grouping, Date.now(), this.own.answers()));
      case "library_lines":
        return linesLocally(this.books, this.readers, (args.ids as number[]) ?? []);
      case "library_series":
        return seriesLocally(this.books, args.question as GroupQuestion);
      case "library_authors":
        return authorsLocally(this.books, args.question as GroupQuestion);
      case "library_tags":
        return tagsLocally(this.books, args.question as GroupQuestion);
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
        const shelf = args.id === TO_READ && args.on ? this.life.toRead() : this.shelves.find((s) => s.id === args.id);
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
          ...this.notes.details(book.id),
          book,
          description: null,
          publisher: null,
          identifiers: {},
          files: [{ name: `${book.title}.epub`, format: "EPUB", size: 1e6 }],
          sources: {},
          finished: this.life.finished(book.id),
          history: 0,
          folder: `D:/Books/${book.path}`,
        };
      }
      case "book_own_covers": {
        const book = this.book(args.id);
        const spares = (this.spares.get(book.id) ?? []).map((name, n) => ({ name, thumb: `D:/Data/thumbs/spare-${book.id}-${n}.jpg`, w: 400 + n, h: 600, version: 1 }));
        return { cover: book.hasCover ? { w: 600, h: 900 } : null, spares };
      }
      case "book_delete_cover": {
        const book = this.book(args.id);
        const spare = args.spare as string | null;
        if (spare) {
          const kept = this.spares.get(book.id) ?? [];
          if (!kept.includes(spare)) throw { code: "notFound", detail: spare };
          this.spares.set(
            book.id,
            kept.filter((name) => name !== spare),
          );
          return { book, gone: "systemBin" };
        }
        if (!book.hasCover) throw { code: "notFound", detail: "cover.jpg" };
        const changed: Book = { ...book, hasCover: false };
        this.books = this.books.map((b) => (b.id === book.id ? changed : b));
        return { book: changed, gone: "systemBin" };
      }
      // the sources asked about the books chosen (`sort_collect`): a batch of what they have now
      case "sort_collect":
        this.batch = madeUpBatch(
          String(args.name),
          (args.books as number[]).map((id) => this.book(id)),
        );
        return this.batch;
      case "sort_batch":
        if (!this.batch || this.batch.id !== args.id) throw { code: "notFound", detail: String(args.id) };
        return { ...this.batch, choices: { ...this.batch.choices } };
      case "sort_set_choice":
        if (!this.batch) throw { code: "notFound", detail: String(args.id) };
        // (a choice made on an older proposal is refused, `set_choice_seen`)
        if (args.revision !== undefined && args.revision !== revisionOf(this.batch, Number(args.book))) throw { code: "batchChanged", detail: String(args.book) };
        this.batch.choices[String(args.book)] = args.choice as BookChoice;
        return null;
      // the validated books written (`folder/apply.rs`): each as proposed, and organized
      case "sort_apply": {
        if (!this.batch) throw { code: "notFound", detail: String(args.id) };
        const applied = [];
        for (const d of this.batch.batch.books) {
          const choice = this.batch.choices[String(d.id)];
          if (choice?.status !== "validated") continue;
          this.batch.choices[String(d.id)] = { ...choice, status: "applied", appliedAt: 1, history: `h-${d.id}` };
          this.books = this.books.map((b) =>
            b.id === d.id ? { ...b, title: d.proposed.title, series: d.proposed.series, seriesIndex: d.proposed.series ? d.proposed.seriesIndex : null, organized: true } : b,
          );
          applied.push({ book: d.id, fields: ["title", "series"], cover: false, folder: d.path });
        }
        // (an order written is the saga's from then on)
        const order = this.batch.order;
        if (order && applied.length) this.rules = { ...this.rules, sagas: { ...this.rules.sagas, [order.name]: { numbers: order.numbers, read: order.read } } };
        return { applied, failed: [] };
      }
      // the user's rules (`folder/rules.rs`)
      case "rules_get":
        return this.rules;
      case "rules_waiting":
        return [...this.rulesWaiting];
      case "rules_set":
        return (this.rules = args.rules as OrganizeRules);
      case "rules_settle": {
        const settled = this.rulesWaiting.find((w) => w.id === args.id);
        if (!settled) throw { code: "notFound", detail: String(args.id) };
        this.rulesWaiting = this.rulesWaiting.filter((w) => w !== settled);
        if (args.keep && settled.rule.kind === "seriesAlias") this.rules = { ...this.rules, seriesAliases: { ...this.rules.seriesAliases, [settled.rule.from]: settled.rule.to } };
        else if (args.keep && settled.rule.kind === "tagProtected") this.rules = { ...this.rules, tagsProtected: [...this.rules.tagsProtected, settled.rule.tag] };
        return this.rules;
      }
      // one book of the batch put back as it was before it was written (`revert_in_batch`)
      case "sort_revert": {
        const choice = this.batch?.choices[String(args.book)];
        const d = this.batch?.batch.books.find((x) => x.id === Number(args.book));
        if (!this.batch || !choice || !d || choice.status !== "applied") throw { code: "nothingToUndo", detail: String(args.book) };
        this.batch.choices[String(d.id)] = { ...choice, status: "pending", appliedAt: null, history: undefined };
        const back: Book = { ...this.book(d.id), title: d.current.title, series: d.current.series, seriesIndex: d.current.series ? d.current.seriesIndex : null, organized: false };
        this.books = this.books.map((b) => (b.id === d.id ? back : b));
        // (its last book taken back, a saga is no longer in the order kept)
        const order = this.batch.order;
        if (order && !Object.values(this.batch.choices).some((c) => c.status === "applied"))
          this.rules = { ...this.rules, sagas: Object.fromEntries(Object.entries(this.rules.sagas ?? {}).filter(([name]) => name !== order.name)) };
        return back;
      }
      case "enhance_small_covers":
        return [...this.smallCovers];
      case "duplicates_find":
        return [];
      case "cancel_sort_collect":
        return null;
      case "convert_offers":
        return [];
      case "book_cover":
        return new ArrayBuffer(0);
      case "book_enhance_status":
        return { supported: false, installed: false, downloadBytes: 0, cover: { w: 600, h: 900 }, small: false, blurry: false, margins: false, engine: false };
      case "book_set_read":
        return this.life.read(args.id, !!args.read, (args.on as string | null) ?? null);
      // (of the form of one book, what it writes in the library's own fields is kept here)
      case "book_update": {
        const changed = this.own.written(this.book(args.id), (args.edit as BookEdit | undefined)?.fields);
        this.books = this.books.map((b) => (b.id === changed.id ? changed : b));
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
          changed.push(book);
          return [book];
        });
        for (const [i, { id }] of changed.entries()) changed[i] = this.life.read(id, args.what === "read", null);
        return { changed, removed, libraryBin: this.noRecycleBin ? removed : [], failed: [], stopped: false };
      }
      case "books_edit": {
        // (in the order given, as `folder/edit.rs`: a series is numbered so)
        const order = new Map((args.books as { id: number }[]).map((b, at) => [b.id, at]));
        const changed: Book[] = [];
        this.books = this.books.map((book) => {
          const at = order.get(book.id);
          if (at === undefined || unchanged(book, args.change as Change, at)) return book;
          this.own.written(book, (args.change as Change).fields);
          const now = applied(book, args.change as Change, at);
          changed.push(now);
          return now;
        });
        return { changed, removed: [], libraryBin: [], failed: [], stopped: false };
      }
      // A tag renamed, or made one with another (session 36): on every book that has it
      case "tag_renaming": {
        const [from, to] = [tidyName(String(args.from)), tidyName(String(args.to))];
        if (!from || !to || from === to) throw { code: from === to ? "tagSame" : "tagEmpty", detail: to };
        return { books: this.books.filter((b) => b.tags.includes(from)).length, joins: this.books.filter((b) => b.tags.includes(to)).length };
      }
      case "tag_rename": {
        const [from, to] = [tidyName(String(args.from)), tidyName(String(args.to))];
        if (!from || !to || from === to) throw { code: from === to ? "tagSame" : "tagEmpty", detail: to };
        const changed: Book[] = [];
        this.books = this.books.map((book) => {
          const tags = tagsRenamed(book.tags, from, to);
          if (!tags) return book;
          const now = { ...book, tags };
          changed.push(now);
          return now;
        });
        return { changed, removed: [], libraryBin: [], failed: [], stopped: false };
      }
      // What was read, from another service's file (`edit::bring_each`)
      case "readings_bring": {
        const changed = (args.books as Parameters<LifeStandIn["bring"]>[0][]).map((said) => this.life.bring(said));
        return { changed, removed: [], libraryBin: [], failed: [], stopped: false };
      }
      // One book, its files, its folder (`folder/merge.rs`, `folder/names.rs`)
      case "books_compare": {
        const keep = this.book(args.keep);
        const other = this.book(args.other);
        return {
          keep,
          other,
          fields: [
            ...(keep.title === other.title ? [] : [{ name: "title", keep: keep.title, other: other.title, proposed: "keep" }]),
            // (as a card writes them: the window says them in words)
            { name: "identifiers", keep: { isbn: "9780552131063" }, other: { isbn: "9780552131063", amazon: "B000OCXI3K" }, proposed: "keep" },
            { name: "published", keep: "1987-11-12T00:00:00Z", other: null, proposed: "keep" },
          ],
          same: 8,
          formats: other.formats,
          covers: keep.hasCover && other.hasCover,
          coverProposed: "keep",
        };
      }
      case "books_merge": {
        const keep = this.book(args.keep);
        const picks = args.others as { id: number; picks: { fields: Record<string, string> } }[];
        const others = picks.map((o) => this.book(o.id));
        const title = picks.some((o) => o.picks.fields.title === "other") ? others[0].title : keep.title;
        const book: Book = { ...keep, title, formats: [...new Set([...keep.formats, ...others.flatMap((b) => b.formats)])] };
        const gone = others.map((b) => b.id);
        this.books = this.books.flatMap((b) => (b.id === keep.id ? [book] : gone.includes(b.id) ? [] : [b]));
        return { book, formats: others.flatMap((b) => b.formats), gone, libraryBin: this.noRecycleBin ? gone.length : 0 };
      }
      case "book_attach": {
        const book = this.book(args.id);
        const format = (String(args.path).split(".").pop() ?? "").toUpperCase();
        const there = book.formats.includes(format);
        if (there && !args.replace) throw { code: "formatThere", detail: format };
        const now: Book = there ? book : { ...book, formats: [...book.formats, format] };
        this.books = this.books.map((b) => (b.id === book.id ? now : b));
        return { book: now, format, replaced: there };
      }
      case "folders_rename_plan": {
        const moves = this.books.map((b) => ({ id: b.id, title: b.title, from: `${b.path} (${b.id})`, to: b.path }));
        return { books: this.books.length, folders: moves.length, examples: moves.slice(0, 10), cannot: [], calibre: false };
      }
      case "folders_rename":
        return { renamed: this.books.length, cannot: [], stopped: false };
      case "check_releases":
      case "cancel_releases":
        return false;
      case "gesture_last": {
        const found = this.lastGesture(!!args.back);
        return found ? { number: found.number, what: found.what } : null;
      }
      case "gesture_turn":
        return this.turnGesture(!!args.back, (args.number as number | null) ?? null);
      case "cancel_gesture_turn":
        return null;
    }
    return this.life.answer(cmd, args) ?? null;
  }

  // ---- The journal of gestures (`folder/undo.rs`), kept here as what the books and the shelves
  // were before each gesture and after it.

  /** The gestures made, oldest first: `done` until taken back. */
  readonly gestures: Gesture[] = [];

  private snapshot(): Snapshot {
    return { books: this.books.map((b) => ({ ...b })), shelves: this.shelves.map((s) => ({ ...s, books: [...s.books] })), fields: this.own.kept(), life: this.life.kept() };
  }

  private gestureOf(cmd: string, args: Record<string, unknown>): { kind: string; ids: number[]; shelf?: string; name?: string } | null {
    const life = this.life.gesture(cmd, args);
    if (life) return { kind: life, ids: [Number(args.id)] };
    switch (cmd) {
      case "book_update":
        return { kind: "edit", ids: [Number(args.id)] };
      case "book_set_cover":
      case "book_cover_from_web":
      case "book_use_spare":
        return { kind: "cover", ids: [Number(args.id)] };
      case "book_delete_cover":
        return { kind: "coverDeleted", ids: [Number(args.id)] };
      case "book_set_read":
        return { kind: args.read ? "read" : "unread", ids: [Number(args.id)] };
      case "book_remove":
        return { kind: "remove", ids: [Number(args.id)] };
      case "books_to_each":
        return { kind: String(args.what), ids: (args.books as { id: number }[]).map((b) => b.id) };
      case "books_edit":
        return { kind: "editMany", ids: (args.books as { id: number }[]).map((b) => b.id) };
      case "tag_rename":
        return { kind: "tagRenamed", ids: [], name: tidyName(String(args.to)) };
      case "shelf_put":
        return { kind: args.on ? "shelfOn" : "shelfOff", ids: (args.books as number[]) ?? [], shelf: String(args.id) };
      case "books_merge":
        return { kind: "merge", ids: [Number(args.keep), ...(args.others as { id: number }[]).map((o) => o.id)] };
      case "book_attach":
        return { kind: "attach", ids: [Number(args.id)] };
      case "readings_bring":
        return { kind: "readings", ids: (args.books as { id: number }[]).map((b) => b.id) };
      case "calibre_columns_bring":
        return { kind: "columnsBrought", ids: [] };
      case "field_remove":
        return { kind: "fieldRemoved", ids: [], name: this.own.fields().find((field) => field.id === args.id)?.name };
      case "folders_rename":
        return { kind: "rename", ids: this.books.map((b) => b.id) };
    }
    return null;
  }

  private note(gesture: { kind: string; ids: number[]; shelf?: string; name?: string }, before: Snapshot) {
    // (books made one are named by the one kept, as the Rust side names them)
    const one = gesture.ids.length === 1 || gesture.kind === "merge" ? before.books.find((b) => b.id === gesture.ids[0]) : undefined;
    const shelf = gesture.shelf ? before.shelves.find((s) => s.id === gesture.shelf) : undefined;
    // a gesture made drops those taken back
    const kept = this.gestures.filter((g) => g.done);
    this.gestures.splice(0, this.gestures.length, ...kept);
    this.gestures.push({
      number: (this.gestures[this.gestures.length - 1]?.number ?? 0) + 1,
      what: { kind: gesture.kind, count: gesture.kind === "fieldRemoved" ? 1 : gesture.ids.length, name: gesture.name ?? shelf?.name ?? one?.title ?? "" },
      ids: gesture.ids,
      before,
      after: this.snapshot(),
      done: true,
      backAs: 0,
    });
  }

  private lastGesture(back: boolean, number: number | null = null): Gesture | undefined {
    const order = back ? [...this.gestures].reverse() : [...this.gestures].sort((a, b) => b.backAs - a.backAs);
    return order.find((g) => g.done === back && (number === null || g.number === number));
  }

  private turnGesture(back: boolean, number: number | null) {
    const none = { number: null, what: null, count: 0, changed: [], gone: [], shelves: false, left: [], kept: false, stopped: false };
    const found = this.lastGesture(back, number);
    if (!found) return none;
    if (notItsTurn(this.gestures, found, back)) {
      const title = this.books.find((b) => found.ids.includes(b.id))?.title ?? found.what.name;
      return { ...none, number: found.number, what: found.what, left: [{ title, error: { code: "changedSince", detail: title } }] };
    }
    const to = back ? found.before : found.after;
    this.books = to.books.map((b) => ({ ...b }));
    this.shelves = to.shelves.map((s) => ({ ...s, books: [...s.books] }));
    this.own.all = to.fields.map((f) => ({ ...f }));
    this.life.restore(to.life);
    found.done = !back;
    if (back) found.backAs = 1 + Math.max(...this.gestures.map((g) => g.backAs));
    const changed = this.books.filter((b) => found.ids.includes(b.id));
    const gone = found.ids.filter((id) => !this.books.some((b) => b.id === id));
    return {
      ...none,
      number: found.number,
      what: found.what,
      count: found.ids.length,
      changed,
      gone,
      // (a book become read left "To read")
      shelves: found.what.kind.startsWith("shelf") || found.what.kind === "read",
      fields: ["columnsBrought", "fieldRemoved"].includes(found.what.kind),
    };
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
        const gesture = this.gestureOf(cmd, args);
        if (!gesture) return own ? own(args) : this.ownAnswer(cmd, args);
        const before = this.snapshot();
        const were = new Map(this.books.map((b) => [b.id, b]));
        const answered = own ? own(args) : this.ownAnswer(cmd, args);
        const note = <T>(result: T) => {
          // (an edit of several books notes the books it changed, as the Rust side does)
          if (cmd === "books_edit" || cmd === "tag_rename") gesture.ids = (result as { changed: Book[] }).changed.map((b) => b.id);
          if (cmd === "calibre_columns_bring") gesture.ids = this.books.filter((b) => were.get(b.id) !== b).map((b) => b.id);
          if (gesture.ids.length || cmd === "field_remove") this.note(gesture, before);
          return result;
        };
        return answered instanceof Promise ? answered.then(note) : note(answered);
      },
      { shouldMockEvents: true },
    );
    return this;
  }
}
