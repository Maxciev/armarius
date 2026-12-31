// Development-only test mode: when the interface runs in a regular browser
// (without Tauri), it reads public/dev/library.json, public/dev/releases.json and
// public/dev/thumbs/. These files are never committed (see .gitignore).
import { assistantStandIn } from "./devAssistant";
import { discoverStandIn } from "./devDiscover";
import { DevFields } from "./devFields";
import { foundStandIn } from "./devFound";
import { TextStandIn } from "./madeUpText";
import { DictionaryStandIn } from "./dictionaryLocally";
import { NotesStandIn } from "./notesLocally";
import { notItsTurn } from "./gesturesLocally";
import { namesLocally } from "./completing";
import { facetsLocally, findLocally, type Shelf, type ShelfSearch } from "./finding";
import type { Book, BookEdit, ConnectorSettings, ConnectorState, MailAccount, MailSignIn } from "./types";
import { CONNECTOR_OFF } from "./connector";
import { SERVED_OFF, type Served, type ServedState } from "./served";
import type { TakenFrom, TakingOffer, TakingReport, TakingState } from "./taking";
import { splitAuthors } from "./library";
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
} from "./questions";
import type { KnownReader, ReaderSync } from "./readers";
import type { ReviewBatch } from "./sorting";
import { applied, unchanged, type Change } from "./editBooks";
import type { Field } from "./ownFields";
import { TO_READ, today } from "./readingLife";
import { LifeStandIn } from "./readingLifeLocally";
import { PeopleStandIn } from "./peopleLocally";

type Internals = {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
  convertFileSrc: (path: string) => string;
  transformCallback: (cb: unknown) => number;
  unregisterCallback: (id: number) => void;
};

async function readJson(path: string): Promise<unknown | null> {
  // ?emptylib in the address: a library with no book yet (its empty pages, session 52)
  if (path === "/dev/library.json" && new URLSearchParams(location.search).has("emptylib")) return [];
  const res = await fetch(path);
  return res.ok ? res.json() : null;
}

export function installDevMock() {
  const w = window as unknown as { __TAURI_INTERNALS__?: Internals; __TAURI_EVENT_PLUGIN_INTERNALS__?: unknown };
  if (w.__TAURI_INTERNALS__) return;
  w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  let next = 1;
  // events: the handlers the interface registered, so that the mock can send progress
  const callbacks = new Map<number, (event: unknown) => void>();
  const listeners = new Map<string, Set<number>>();
  const emit = (event: string, payload: unknown) => {
    for (const handler of listeners.get(event) ?? []) callbacks.get(handler)?.({ event, id: handler, payload });
  };
  // "Sharpen this cover": the engine is "downloaded" once, the cover is then four times as large
  let engineHere = false;
  // the colour chosen for each reader, in Settings › Design
  const readerColors = new Map<string, string>();
  const readerOwners = new Map<string, string>();
  const sharpened = new Set<number>();
  // the books whose cover in reserve was deleted (`book_delete_cover`)
  const sparesGone = new Set<number>();
  const lineWaiting: { book: number; cover?: unknown; batch?: string }[] = [];
  const lineRunning = new Map<number, { percent: number; stopped: boolean }>();
  const lineDone: { book: number; before: { w: number; h: number }; after: { w: number; h: number }; batch?: string }[] = [];
  const lineFailed: { book: number; error: { code: string; detail: string } }[] = [];
  let lineAsked = 0;
  let lineFinished = 0;
  const lineView = () => ({
    running: [...lineRunning].map(([book, run]) => ({ book, progress: { phase: "enhance", percent: run.percent } })),
    waiting: lineWaiting.map((job) => job.book),
    done: [...lineDone],
    failed: [...lineFailed],
    asked: lineAsked,
    finished: lineFinished,
  });
  const lineStep = () => {
    while (lineRunning.size < 3 && lineWaiting.length) {
      const job = lineWaiting.shift()!;
      const run = { percent: 0, stopped: false };
      lineRunning.set(job.book, run);
      const timer = setInterval(() => {
        run.percent += 12.5;
        if (run.stopped || run.percent >= 100) {
          clearInterval(timer);
          lineRunning.delete(job.book);
          if (run.stopped) lineAsked -= 1;
          else if (new URLSearchParams(location.search).get("sharp") === "nocard") {
            lineFailed.push({ book: job.book, error: { code: "enhanceNoVulkan", detail: "invalid gpu device" } });
            lineFinished += 1;
          } else {
            sharpened.add(job.book);
            engineHere = true;
            lineDone.push({ book: job.book, before: { w: 600, h: 900 }, after: { w: 1467, h: 2200 }, batch: job.cover ? job.batch : undefined });
            // (the cover chosen online is the book's own now: the batch's choice follows)
            if (job.cover && sortBatch)
              sortBatch.choices[String(job.book)] = { ...(sortBatch.choices[String(job.book)] ?? { status: "pending", refused: [] }), cover: "current" } as { status: string };
            lineFinished += 1;
          }
          lineStep();
        }
        emit("enhance-queue", lineView());
      }, 450);
    }
    emit("enhance-queue", lineView());
  };
  const duplicatesGone = new Set<number>();
  let textsCompared = false;
  let releasesRun: { stopped: boolean } | null = null;
  // "To sort": one batch read from public/dev/sort-batch.json (written by examples/sort_dump.rs)
  let sortBatch: {
    id: string;
    name: string;
    source: string;
    openedAt: number;
    batch: { books: { id: number; flags: unknown[] }[] };
    choices: Record<string, { status: string }>;
    warnings?: unknown[];
  } | null = null;
  let sortOpened = new URLSearchParams(location.search).has("assistant");
  let sortCollected: { name: string; libraryIds: boolean } | null = null;
  // an assistant's words in it, and the user's rules (?assistant in the address, see devAssistant.ts)
  const assistant = assistantStandIn(new URLSearchParams(location.search).get("assistant"));
  // "Stop" pressed while the sources are asked (`cancel_sort_collect`)
  let collectStopped = false;
  const loadSortBatch = async () => {
    if (!sortBatch)
      sortBatch = (assistant.order(((await libraryView())?.books ?? []) as unknown as Book[]) as unknown as typeof sortBatch) ?? ((await readJson("/dev/sort-batch.json")) as typeof sortBatch);
    assistant.speak(sortBatch as unknown as ReviewBatch | null);
    return sortBatch;
  };
  // ?welcome in the address: no library yet, as at the very first opening
  let noLibrary = new URLSearchParams(location.search).has("welcome");
  // Armarius's own library, the test library standing in for it (made again in memory when one is
  // chosen from the first opening)
  let libraryFolder: string | null = noLibrary ? null : "D:/Books/Armarius";
  // ?phone in the address: a phone, whose books are taken from a computer (with ?welcome: before the first ones)
  const phone = new URLSearchParams(location.search).has("phone");
  let takingFrom: TakenFrom | null = phone && !noLibrary ? { address: "http://192.168.1.20:8380", name: "Library PC", shelves: null, last: "2026-12-28T19:30:00Z" } : null;
  let readerBooks: number[] = [];
  let readerFamily = "generic";
  const readerProfiles = [
    { id: "kobo", name: "Kobo", formats: ["KEPUB", "EPUB", "PDF", "CBZ", "CBR", "MOBI", "TXT", "RTF"] },
    { id: "kindle", name: "Kindle", formats: ["AZW3", "AZW", "MOBI", "PRC", "KFX", "AZW4", "PDF", "TXT"] },
    { id: "pocketbook", name: "PocketBook / Vivlio", formats: ["EPUB", "PDF", "FB2", "MOBI", "DJVU", "CBZ", "CBR", "DOCX", "RTF", "TXT"] },
    { id: "generic", name: "", formats: ["EPUB", "KEPUB", "PDF", "MOBI", "AZW3", "FB2", "CBZ", "CBR", "TXT"] },
  ];
  // the pretend phone, once the user said to use it as a reader
  let phoneAllowed = false;
  const bookEdits = new Map<number, { title: string; authors: string[] }>();
  // the books changed by the dialog of the books chosen (`books_edit`): their lines as changed
  const manyEdits = new Map<number, Record<string, unknown>>();
  // the library's own fields, and calibre's columns (`devFields.ts`)
  const own = new DevFields(new URLSearchParams(location.search));
  // "Convert": formats made by the pretend converter, by book
  const convertedFormats = new Map<number, { format: string; from: string }[]>();
  const WRITABLE = ["EPUB", "KEPUB", "AZW3"];
  let convertStopped = false;
  const formatsOf = (book: { id: number; formats: string[] }) => [...book.formats, ...(convertedFormats.get(book.id) ?? []).map((c) => c.format)];
  const readingNotes = (): Record<string, unknown> => {
    try {
      return JSON.parse(localStorage.getItem("armarius.dev.reading") ?? "{}") ?? {};
    } catch {
      return {};
    }
  };
  const keepReading = (change: Record<string, unknown>) => {
    localStorage.setItem("armarius.dev.reading", JSON.stringify({ ...readingNotes(), ...change }));
    return null;
  };
  // the e-reader: what it "holds" (the books of a few authors), what was read on it
  /** What was made here of the books' reading: read, set aside, their days and their ratings. */
  const lifeEdits = new Map<number, Pick<Book, "read" | "finished" | "rating">>();
  /** The books as last given: what a reading life answers from. */
  let heldBooks: Book[] = [];
  let madeUpLife = new URLSearchParams(location.search).has("life");
  // books "removed" from the library (until the page is loaded again)
  const removedBooks = new Set<number>();
  // the books being marked or removed were told to stop
  let eachStopped = false;
  // the renaming of every folder was told to stop
  let renameStopped = false;
  let readerGone = false;
  // books put on the reader by hand that the library does not have (session 65): eleven, or with
  // ?reader5000 in the address enough for a reader of 5,000 books; those added to the library or
  // removed from the reader since the page was loaded
  const strangersAdded = new Map<string, number>();
  const strangersRemoved = new Set<string>();
  const readerShelf = async () => {
    const books = ((await readJson("/dev/library.json")) as { id: number; title: string; authors: string[]; series: string | null; seriesIndex?: number }[] | null) ?? [];
    const held = books.filter((b) => b.id % 3 !== 0 || readerBooks.includes(b.id));
    const mine = held.map((b, n) => ({
      path: `${b.authors[0]}/${b.title}.epub`,
      title: n % 9 === 0 ? `${b.title} [${(n % 7) + 1}]` : b.title,
      authors: b.authors,
      book: b.id,
      source: readerBooks.includes(b.id) ? "armarius" : "calibre",
      read: n % 11 === 0 ? { status: "read", percent: 100, date: "2026-11-11T21:28:11Z" } : n % 29 === 0 ? { status: "reading", percent: 40, date: "2026-11-20T21:28:11Z" } : null,
      outdated: n % 9 === 0 ? ["title"] : n % 40 === 0 ? ["cover"] : [],
      series: b.series,
      seriesIndex: b.series ? (b.seriesIndex ?? null) : null,
      format: n % 13 === 0 ? "KEPUB" : "EPUB",
      size: 300_000 + ((b.id * 7919) % 2_400_000),
    }));
    const many = new URLSearchParams(location.search).has("reader5000") ? Math.max(11, 5000 - mine.length) : 11;
    const names = ["Ilse Brandt", "Tomás Ferreira", "Yuki Aoyama", "Marguerite Lenoir", "Oskar Lind"];
    const strangers = Array.from({ length: many }, (_, n) => {
      const author = names[n % names.length];
      const title = ["Winter Harbour", "The Glass Orchard", "Salt and Ember", "A Map of Quiet Rooms", "Northern Letters", "The Last Ferry"][n % 6] + (n >= 6 ? ` ${Math.floor(n / 6) + 1}` : "");
      const path = `${author}/${title}.${n % 4 === 3 ? "pdf" : "epub"}`;
      return {
        path,
        title,
        authors: [author],
        book: strangersAdded.get(path) ?? null,
        source: "other",
        read: n % 5 === 0 ? { status: "reading", percent: 20, date: "2026-12-01T20:00:00Z" } : null,
        outdated: [],
        series: n % 3 === 0 ? "Tidewater" : null,
        seriesIndex: n % 3 === 0 ? Math.floor(n / 3) + 1 : null,
        format: n % 4 === 3 ? "PDF" : "EPUB",
        size: 180_000 + ((n * 104_729) % 9_000_000),
      };
    }).filter((b) => !strangersRemoved.has(b.path));
    return [...mine, ...strangers];
  };
  const libraryView = async (): Promise<{ folder: string; books: { id: number; thumb?: string }[]; [more: string]: unknown } | null> => {
    const raw = (await readJson("/dev/library.json")) as { id: number; authors?: string[] }[] | null;
    if (!raw || noLibrary || !libraryFolder) return null;
    const books = raw
      .filter((b) => !removedBooks.has(b.id))
      // (two authors written in one name are two, as the index reads a card)
      .map((b) => (b.authors ? { ...b, authors: splitAuthors(b.authors) } : b))
      // (the test library's thumbnails are named by number, as 0.4.0 named them)
      .map((b): { id: number; thumb?: string } => ({ thumb: `${b.id}.jpg`, ...b }))
      .map((b) => ({ ...own.line(b), ...manyEdits.get(b.id), ...lifeEdits.get(b.id) }));
    heldBooks = books as unknown as Book[];
    // ?life in the address: two years of reading, goals, and four books to read
    if (madeUpLife && heldBooks.length > 40) {
      madeUpLife = false;
      life.madeUp(heldBooks);
      return libraryView();
    }
    // ?notwatched in the address: the system would not watch the folder
    const watch = new URLSearchParams(location.search).has("notwatched") ? { watched: false, notWatched: { code: "watchRefused", detail: "too many folders for inotify" } } : { watched: true };
    return {
      watch,
      folder: libraryFolder,
      folderReachable: true,
      importedAt: 0,
      thumbsDir: "/dev/thumbs",
      books,
      loadMs: 0,
    };
  };
  /** What the window is sent of the library: how many books it has, not the books (session 26). */
  const sentView = (view: Awaited<ReturnType<typeof libraryView>>) => (view ? { ...view, books: view.books.length } : null);
  // books sent by mail (docs/MAIL.md): the readers added by hand, the address of each; ?mail in the
  // address: an account saved, a Kindle that has an address and one added by hand (?mail=one: the
  // first alone)
  const mailReady = new URLSearchParams(location.search).has("mail");
  const readersForgotten = new Set<string>(new URLSearchParams(location.search).get("mail") === "one" ? ["mail:1"] : []);
  const readerAddresses = new Map<string, string>(
    mailReady
      ? [
          ["C3-Kindle", "someone@kindle.com"],
          ["mail:1", "someone.else@kindle.com"],
        ]
      : [],
  );
  const handAdded: KnownReader[] = mailReady ? [{ key: "mail:1", name: "Kindle Scribe", profile: "kindle", seenAt: "", books: [] }] : [];
  const mailFormatsOf = (profile: string) => (profile === "kindle" ? ["EPUB", "PDF", "TXT", "RTF", "HTML"] : (readerProfiles.find((p) => p.id === profile)?.formats ?? []));
  let mailStopped = false;
  // signing in to the mail account: ?mailsignin in the address, a build that can (?mailsignin=google
  // and ?mailsignin=microsoft: signed in there already; ?mailsignin=elsewhere: at Microsoft, with an
  // address of Gmail's; ?mailsignin=lost: at Google, the leave no longer taken once tried); the
  // browser is never opened, and the user "says yes" after a while
  // (?mailwaits: never, and the provider told of a sign-out never answers; ?mailsaysno: they refuse)
  const mailQuery = new URLSearchParams(location.search);
  const mailSignIn = mailQuery.get("mailsignin");
  const signedInAt = (provider: MailSignIn): MailAccount =>
    provider === "google"
      ? { address: "someone@gmail.com", host: "smtp.gmail.com", port: 465, security: "tls", username: "someone@gmail.com", signIn: provider }
      : { address: "someone@outlook.com", host: "smtp-mail.outlook.com", port: 587, security: "starttls", username: "someone@outlook.com", signIn: provider };
  const elsewhere = { address: "someone@gmail.com", username: "someone@gmail.com" };
  const mailSignedIn = mailSignIn === "microsoft" ? signedInAt("microsoft") : mailSignIn === "elsewhere" ? { ...signedInAt("microsoft"), ...elsewhere } : mailSignIn ? signedInAt("google") : null;
  let mailLeaveTaken = mailSignIn !== "lost";
  // (as the Rust side: what the account lacks, a leave lost being so from then on)
  const dictionary = new DictionaryStandIn();
  const mailAccountReady = () => {
    if (!settings.mail) throw { code: "mailNoAccount", detail: "" };
    if (settings.mail.signIn && !mailLeaveTaken) settings.hasMailSession = false;
    if (settings.mail.signIn && !settings.hasMailSession) throw { code: "mailSignInLost", detail: "Token has been expired or revoked." };
    if (!settings.mail.signIn && !settings.hasMailPassword) throw { code: "mailNoPassword", detail: "" };
  };
  let mailSignInGivenUp: (() => void) | null = null;
  // the e-readers this library knows, and what each held when last seen
  // (?kobosync in the address: the Kobo syncs with Armarius already; ?kobosync=away: it is not plugged in)
  const koboAsked = new URLSearchParams(location.search).get("kobosync");
  let koboSync: ReaderSync = koboAsked === "" ? { on: true, shelf: null, asked: new Date(Date.now() - 7_200_000).toISOString() } : { on: false, shelf: null, asked: null };
  const knownReaders = async (): Promise<KnownReader[]> => {
    const books = (await readerShelf()).flatMap((b) => (b.book === null ? [] : [b.book]));
    const known = [
      { key: "A1-KOBOeReader", name: "Kobo Libra 2", profile: "kobo", seenAt: "2026-11-23T20:47:04Z", books },
      { key: "C3-Kindle", name: "Kindle", profile: "kindle", seenAt: "2026-08-02T10:00:00Z", books: books.filter((_, n) => n % 5 === 0) },
    ];
    return libraryFolder
      ? [...known, ...handAdded]
          .filter((r) => !readersForgotten.has(r.key))
          .map((r) => {
            const address = readerAddresses.get(r.key) ?? null;
            return {
              ...r,
              color: readerColors.get(r.key) ?? null,
              owner: readerOwners.get(r.key) ?? null,
              person: readerPeople.get(r.key) ?? null,
              nobodys: people.isNobodys({ person: readerPeople.get(r.key) }),
              address,
              mailFormats: address ? mailFormatsOf(r.profile) : [],
              sync: r.profile === "kobo" ? koboSync : null,
            };
          })
      : [];
  };
  // the shelves made in this page; a smart one holds what its search finds now
  const keptShelves: Shelf[] = [];
  const life = new LifeStandIn({
    books: () => heldBooks,
    put: (book) => {
      lifeEdits.set(book.id, { read: book.read, finished: book.finished, rating: book.rating });
      heldBooks = heldBooks.map((b) => (b.id === book.id ? book : b));
    },
    shelves: () => keptShelves,
  });
  // the people of the library (?people in the address: Maxime, Zoé and Léa, the Kobo being Zoé's and
  // the Kindle nobody's; ?people=away: their list is not there; ?people=left-out:
  // it does not name someone whose marks are)
  const readerPeople = new Map<string, string | null>();
  const people = new PeopleStandIn({
    books: () => heldBooks,
    put: (book) => {
      lifeEdits.set(book.id, { read: book.read, finished: book.finished, rating: book.rating });
      heldBooks = heldBooks.map((b) => (b.id === book.id ? book : b));
    },
    life,
    readers: () => ["A1-KOBOeReader", "C3-Kindle", ...handAdded.map((r) => r.key)].map((key) => ({ key, person: readerPeople.get(key), owner: readerOwners.get(key) })),
    putReader: (key, { person, owner }) => {
      readerPeople.set(key, person ?? null);
      if (owner) readerOwners.set(key, owner);
      else readerOwners.delete(key);
    },
  });
  if (new URLSearchParams(location.search).has("people")) {
    people.answer("person_change", { id: "first", change: { name: "Maxime" } });
    for (const name of ["Zoé", "Léa"]) people.answer("person_add", { name });
    people.answer("reader_set_person", { key: "A1-KOBOeReader", person: "person-1" });
    people.isAway = new URLSearchParams(location.search).get("people") === "away";
    if (new URLSearchParams(location.search).get("people") === "left-out") people.leftOut = [{ id: "person-9", name: "", colour: null }];
  }
  let computerName = "Desk";
  let shelfCount = 0;
  const shownShelf = async (shelf: Shelf): Promise<Shelf> => {
    if (!shelf.search) return { ...shelf };
    const view = await libraryView();
    return { ...shelf, books: findLocally((view?.books ?? []) as unknown as Book[], shelf.search.query, shelf.search.filters, [], Date.now(), own.answers()) };
  };
  // the connector for an assistant (docs/CONNECTOR.md); ?connector in the address: on, an assistant
  // connected and what it asked today; ?connector=nobody: on, and nobody yet; ?connector=closed: on,
  // and its door did not open; ?connector=taken: the same, another program holding its place
  const connectorAsked = new URLSearchParams(location.search).get("connector");
  const connectorStarted = Math.floor(Date.now() / 1000) - 900;
  const connectorCalls: ConnectorState["calls"] =
    connectorAsked === ""
      ? [
          { at: connectorStarted + 4, tool: "library_overview", summary: "", books: 312 },
          { at: connectorStarted + 31, tool: "books_find", summary: "The Salt Roads", books: 25 },
          { at: connectorStarted + 40, tool: "books_find", summary: "The Salt Roads", books: 11 },
          { at: connectorStarted + 95, tool: "book_get", summary: "The Lantern Keeper of the Northern Estuary", books: 1 },
          { at: connectorStarted + 102, tool: "book_first_lines", summary: "The Lantern Keeper of the Northern Estuary", books: 1 },
          { at: connectorStarted + 240, tool: "themes_list", summary: "", error: "connectorAreaOff" },
        ]
      : [];
  const connectorNow = (): ConnectorState => ({
    listening: settings.connector.on && connectorAsked !== "closed" && connectorAsked !== "taken",
    taken: connectorAsked === "taken",
    hosts: settings.connector.on && connectorAsked === "" ? [{ name: "Claude Desktop", version: "1.9.2", since: connectorStarted }] : [],
    calls: connectorCalls,
  });
  // the library given to the house (docs/NETWORK.md); ?served in the address: on, on the house's
  // network, and who called today; ?served=nobody: on, for this computer only, and nobody yet;
  // ?served=taken: on, its port held by another program; ?served=elsewhere: on, on a network the user
  // did not allow
  const servedAsked = new URLSearchParams(location.search).get("served");
  const minutesAgo = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString();
  let servedElsewhere = servedAsked === "elsewhere";
  const servedNow = (): ServedState => {
    const { on, port, reach } = settings.served;
    const taken = servedAsked === "taken" && port === SERVED_OFF.port;
    const hosts = reach === "network" ? ["192.168.1.20", "10.0.0.7"] : ["127.0.0.1"];
    const elsewhere = servedElsewhere && reach === "network";
    const listening = on && !taken && !elsewhere;
    return {
      listening,
      failed: !on || listening ? null : taken ? "servedPortTaken" : "servedOtherNetwork",
      addresses: listening ? hosts.map((host) => `http://${host}:${port}`) : [],
      today:
        servedAsked === ""
          ? [
              { address: "192.168.1.34", what: "catalogue", name: "KOReader", calls: 41, books: 0, last: minutesAgo(3) },
              { address: "192.168.1.34", what: "koreader", name: "Kobo Libra Colour", calls: 6, books: 3, last: minutesAgo(1) },
              { address: "192.168.1.27", what: "pages", name: null, calls: 1, books: 0, last: minutesAgo(12) },
            ]
          : [],
      waited: servedAsked === "" ? ["192.168.1.61"] : [],
    };
  };
  const connectorLaunch = (kind: string) => {
    const command = "C:\\Users\\someone\\AppData\\Local\\Armarius\\Armarius.exe";
    const args = ["--mcp"];
    const home = "C:\\Users\\someone";
    const files: Record<string, string> = {
      claudeDesktop: `${home}\\AppData\\Roaming\\Claude\\claude_desktop_config.json`,
      codex: `${home}\\.codex\\config.toml`,
      geminiCli: `${home}\\.gemini\\settings.json`,
    };
    const lines: Record<string, string> = {
      claudeCode: `claude mcp add --scope user --transport stdio armarius -- "${command}" --mcp`,
      geminiCli: `gemini mcp add --scope user armarius "${command}" -- --mcp`,
      grok: `grok mcp add armarius -- "${command}" --mcp`,
      codex: `[mcp_servers.armarius]\ncommand = '${command}'\nargs = ["--mcp"]`,
    };
    return {
      command,
      args,
      file: files[kind] ?? null,
      text: lines[kind] ?? JSON.stringify({ mcpServers: { armarius: { command, args } } }, null, 2),
      bundle: kind === "claudeDesktop",
      fleeting: connectorAsked === "fleeting",
    };
  };
  const settings = {
    keysInVault: true,
    hasGoogleBooksKey: false,
    hasHardcoverToken: false,
    hardcoverTokenFromEnv: false,
    hardcoverKeySaved: false,
    // "?hardcover-key" shows the settings as they are while Armarius is not registered at Hardcover
    hardcoverSignIn: !new URLSearchParams(location.search).has("hardcover-key"),
    hardcoverSignedIn: false,
    hardcoverAccount: null as string | null,
    hardcoverShelves: false,
    hardcoverSignInEnded: false,
    watchFrequency: "weekly",
    preferredStore: null as string | null,
    dictionary: false,
    mail: (mailSignedIn ??
      (mailReady ? { address: "someone@example.com", host: "smtp.example.com", port: 465, security: "tls", username: "someone@example.com", signIn: null } : null)) as MailAccount | null,
    hasMailPassword: mailReady && !mailSignedIn,
    hasMailSession: !!mailSignedIn,
    mailSignIns: (mailSignIn === null ? [] : ["google", "microsoft"]) as MailSignIn[],
    connector: (connectorAsked === null
      ? CONNECTOR_OFF
      : { on: true, areas: { ...CONNECTOR_OFF.areas, organize: true, discover: new URLSearchParams(location.search).has("discover") } }) as ConnectorSettings,
    served: (servedAsked === null ? SERVED_OFF : { ...SERVED_OFF, on: true, reach: servedAsked === "nobody" ? "computer" : "network" }) as Served,
    hasServedPassword: servedAsked !== null,
    person: people.person,
  };
  let signInGivenUp: (() => void) | null = null;
  // what the last reading of the folder found, and the library's bin ("My library")
  const found = foundStandIn();
  // "You might like": ?discover in the address, books proposed (and the area on, with ?connector)
  const discover = discoverStandIn(
    async () => ((await libraryView())?.books ?? []) as unknown as Book[],
    () => emit("discover-changed", null),
  );
  // the text's index (docs/TEXT.md), on texts made up for the library's books: ?text=ready in the
  // address, made already; ?text=making and ?text=stopped, a third of it; without it, off. Once
  // turned on, it is made in some fifteen seconds.
  const text = new TextStandIn((index) => emit("text-index", index));
  const textBooks = async () => ((await libraryView())?.books ?? []) as unknown as Book[];
  const textAsked = new URLSearchParams(location.search).get("text");
  if (textAsked && textAsked !== "off") {
    text.on = true;
    text.paused = textAsked === "stopped";
    void textBooks().then((books) => (text.done = textAsked === "ready" ? books.length : Math.ceil(books.length / 3)));
  }
  window.setInterval(() => {
    if (text.on && !text.paused) void textBooks().then((books) => text.state(books).state === "making" && text.read(books, Math.ceil(books.length / 30)));
  }, 500);
  // a book's highlights, notes and bookmarks
  const notes = new NotesStandIn();
  w.__TAURI_INTERNALS__ = {
    async invoke(cmd, args) {
      if (notes.answers(cmd)) return notes.answer(cmd, args, await textBooks());
      if (text.answers(cmd)) return text.answer(cmd, args, await textBooks());
      if (found.answers(cmd)) return found.answer(cmd, args);
      if (discover.answers(cmd)) return discover.answer(cmd, args);
      if (assistant.answers(cmd)) return assistant.answer(cmd, args);
      if (cmd === "fields" || cmd.startsWith("field_") || cmd.startsWith("calibre_columns")) {
        const said = own.answer(cmd, args ?? {}, ((await libraryView())?.books ?? []) as unknown as Book[]);
        if (said) {
          // (a book every 5 ms, to see the line "under way")
          for (const [at, book] of (said.changed ?? []).entries()) {
            await new Promise((done) => setTimeout(done, 5));
            manyEdits.set(book.id, { ...manyEdits.get(book.id), fields: book.fields });
            emit("books-each", [at + 1, said.changed!.length]);
          }
          return said.said;
        }
      }
      switch (cmd) {
        // ?reading in the address: the first opening after an update, the folder read again with
        // its progress; ?readingfailed: that reading failed, the books known before are shown
        case "get_library": {
          const params = new URLSearchParams(location.search);
          if (params.has("reading") || params.has("readingfailed")) {
            const total = ((await readJson("/dev/library.json")) as unknown[] | null)?.length ?? 0;
            const pause = (ms: number) => new Promise((wait) => setTimeout(wait, ms));
            // each step in the order `scan_in_steps` tells them (the thumbnails come after the
            // opening, as "thumbnails-made")
            const counted = async (step: string, of: number) => {
              for (let done = 0; done <= of; done += Math.max(1, Math.ceil(of / 8))) {
                emit("library-reading", { step, done, total: of });
                await pause(250);
              }
            };
            emit("library-reading", { step: "opening", done: 0, total: 0 });
            await pause(600);
            await counted("folders", Math.ceil(total / 2));
            emit("library-reading", { step: "books", done: 0, total });
            await pause(800);
            await counted("cards", total);
            await counted("writing", total);
            emit("library-reading", { step: "order", done: 0, total: 0 });
            await pause(800);
          }
          const view = sentView(await libraryView());
          return view && params.has("readingfailed") ? { ...view, readingFailed: { code: "io", detail: "D:/Books/Armarius/Pratchett, Terry/Mort: access denied" } } : view;
        }
        // ?update in the address: a new version is waiting; ?version=0.9.0, the version running
        // (with the library and no version seen, "What is new" shows that version's lines once)
        case "app_info":
          return { version: new URLSearchParams(location.search).get("version") ?? "0.1.0", updates: new URLSearchParams(location.search).has("update"), phone };
        // the file the program reads beside itself (scripts/licences.mjs writes it)
        case "licences_text":
          return (await import("../src-tauri/LICENCES.txt?raw")).default;
        case "plugin:app|version":
          return new URLSearchParams(location.search).get("version") ?? "0.9.0";
        case "plugin:updater|check":
          await new Promise((done) => setTimeout(done, 600));
          return new URLSearchParams(location.search).has("update")
            ? { rid: 1, currentVersion: "0.1.0", version: "0.2.0", body: "Faster sorting.\nCovers found online from a book's page.", rawJson: {} }
            : null;
        case "plugin:updater|download_and_install": {
          const channel = args?.onEvent as { onmessage: (event: unknown) => void };
          channel.onmessage({ event: "Started", data: { contentLength: 4000 } });
          for (let n = 0; n < 4; n++) {
            await new Promise((done) => setTimeout(done, 400));
            channel.onmessage({ event: "Progress", data: { chunkLength: 1000 } });
          }
          channel.onmessage({ event: "Finished" });
          await new Promise((done) => setTimeout(done, 800));
          return null;
        }
        case "plugin:process|restart":
          location.search = "?folder";
          return null;
        // the folders likely to hold a library, at the first opening (?welcome in the address)
        case "library_proposed": {
          const books = ((await readJson("/dev/library.json")) as unknown[] | null)?.length ?? 0;
          return [
            { target: "C:\\Users\\Reader\\Calibre Library", kind: "calibre", books },
            { target: "C:\\Users\\Reader\\Documents\\eBooks", kind: "books", books: null },
          ];
        }
        case "library_inspect": {
          const books = ((await readJson("/dev/library.json")) as unknown[] | null)?.length ?? 0;
          // ?found=books|empty|nothing|armarius in the address shows the other answers
          const kind = new URLSearchParams(location.search).get("found") ?? "calibre";
          const some = kind === "empty" || kind === "nothing" ? 0 : kind === "books" ? 312 : books;
          const columns = kind === "calibre" ? own.answer("calibre_columns", {}, [])?.said : [];
          return { target: String(args?.target), kind, books: some, files: some + 112, bytes: 4.33e9, toMove: kind === "books" ? 297 : 0, columns };
        }
        case "library_adopt": {
          await new Promise((done) => setTimeout(done, 1500));
          libraryFolder = String(args?.target);
          noLibrary = false;
          const view = await libraryView();
          const books = (view?.books as unknown[] | undefined)?.length ?? 0;
          return {
            kind: new URLSearchParams(location.search).get("found") ?? "calibre",
            books,
            kept: 0,
            moved: 0,
            missingFiles: [{ book: 101, title: "V for Vendetta", detail: "V for Vendetta - Alan Moore.pdf" }],
            failed: [],
            duplicates: [],
            cancelled: false,
            seconds: 41,
            view,
          };
        }
        case "taking_state":
          return { possible: true, from: takingFrom, hasPassword: !!takingFrom, keysInVault: false } satisfies TakingState;
        case "taking_look": {
          await new Promise((done) => setTimeout(done, 700));
          const books = ((await readJson("/dev/library.json")) as unknown[] | null)?.length ?? 0;
          const shelves = [
            { id: "to-read", name: "To read", kind: "toRead", books: 4 },
            { id: "sea", name: "The sea", books: 12 },
          ];
          return { address: "http://192.168.1.20:8380", name: "Library PC", books, shelves } satisfies TakingOffer;
        }
        case "taking_start": {
          libraryFolder = "/data/library";
          noLibrary = false;
          emit("taking-view", sentView(await libraryView()));
          for (let done = 0; done < 5; done++) {
            emit("taking-progress", { done, total: 5, title: `Book ${done + 1}`, came: 600_000, size: 1_200_000 });
            await new Promise((then) => setTimeout(then, 900));
          }
          takingFrom = { address: String(args?.address), name: "Library PC", shelves: (args?.shelves as string[] | null) ?? null, last: new Date().toISOString() };
          return { taken: 5, changed: 0, total: 5, left: 0, failed: [], stopped: null } satisfies TakingReport;
        }
        case "taking_forget":
          takingFrom = null;
          return { possible: true, from: null, hasPassword: false, keysInVault: false } satisfies TakingState;
        case "taking_cancel":
        case "cancel_library_adopt":
          return null;
        case "book_details": {
          const view = await libraryView();
          const book = (view?.books as { id: number; title: string; hasComments: boolean; formats: string[] }[] | undefined)?.find((b) => b.id === args?.id);
          if (!book) throw { code: "bookNotInLibrary", detail: String(args?.id) };
          const edited = bookEdits.get(book.id) ?? {};
          return {
            finished: life.finished(book.id),
            ...notes.details(book.id),
            // (with what was made of it since: a CBZ made of a CBR is one the window can read)
            book: { ...book, ...edited, formats: formatsOf(book) },
            description: book.hasComments
              ? "<p>Death comes to us all. When he came to Mort, he offered him a job.</p><p>After being assured that being dead was not compulsory, Mort accepted.</p>"
              : null,
            publisher: "Gollancz",
            identifiers: { isbn: "9780552131063" },
            files: [
              ...book.formats.map((format) => ({ name: `${book.title}.${format.toLowerCase()}`, format, size: 1.2e6 })),
              ...(convertedFormats.get(book.id) ?? []).map((c) => ({
                name: `${book.title}.${c.format.toLowerCase()}`,
                format: c.format,
                size: 0.9e6,
                converted: { from: c.from, engine: "Armarius 0.1.0", date: "2026-11-27T14:00:00Z" },
              })),
            ],
            sources: bookEdits.has(book.id) ? { title: [{ code: "manual" }] } : { published: [{ code: "isfdb" }], cover: [{ code: "coverFrom" }] },
            history: bookEdits.has(book.id) ? 1 : 0,
            folder: "D:/Books/Armarius/Terry Pratchett/Mort",
          };
        }
        case "book_cover":
          return (await fetch(`/dev/thumbs/${args?.id}.jpg`)).arrayBuffer();
        case "covers_sharp":
          // (the developer's thumbnails are the only pictures: none sharper)
          return (args?.asks as { id: number }[]).map((a) => ({ id: a.id, height: 0, path: null }));
        case "book_update": {
          const id = Number(args?.id);
          const edit = args?.edit as BookEdit;
          const book = (((await libraryView())?.books ?? []) as unknown as Book[]).find((b) => b.id === id);
          if (book) manyEdits.set(id, { ...manyEdits.get(id), rating: edit.rating ? edit.rating * 2 : null, fields: own.written(book, edit.fields).fields });
          bookEdits.set(id, { title: edit.title, authors: edit.authors });
          return null;
        }
        case "book_undo":
          bookEdits.delete(Number(args?.id));
          return null;
        // ?sharp=installed|unsupported|nocard|large|blurry|margins in the address shows the other answers
        case "book_enhance_status": {
          const sharp = new URLSearchParams(location.search).get("sharp");
          const large = sharp === "large" || sharpened.has(Number(args?.id));
          const blurry = sharp === "blurry" && !large;
          const margins = sharp === "margins" && !large;
          const cover = large ? { w: 1467, h: 2200 } : blurry ? { w: 1744, h: 2632 } : margins ? { w: 1240, h: 1752 } : { w: 600, h: 900 };
          return { supported: sharp !== "unsupported", installed: engineHere || sharp === "installed", downloadBytes: 45474481, cover, small: !large, blurry, margins, engine: !large && !margins };
        }
        case "enhance_candidate_blurry": {
          const sharp = new URLSearchParams(location.search).get("sharp");
          return { blurry: sharp === "blurry", margins: sharp === "margins", engine: sharp !== "margins" };
        }
        // covers enhanced in the background: three at a time, each a few seconds
        case "enhance_queue":
          return lineView();
        case "enhance_add": {
          const jobs = (args?.jobs as { book: number; cover?: unknown; batch?: string }[]).filter((job) => !args?.onlySmall || job.cover || !sharpened.has(job.book));
          if (!lineRunning.size && !lineWaiting.length) {
            lineDone.length = 0;
            lineFailed.length = 0;
            lineAsked = 0;
            lineFinished = 0;
          }
          for (const job of jobs) {
            if (lineRunning.has(job.book) || lineWaiting.some((w) => w.book === job.book)) continue;
            lineWaiting.push(job);
            lineAsked += 1;
          }
          lineStep();
          return lineView();
        }
        case "enhance_cancel": {
          const book = args?.book as number | null;
          const before = lineWaiting.length;
          for (let i = lineWaiting.length - 1; i >= 0; i--) if (book === null || lineWaiting[i].book === book) lineWaiting.splice(i, 1);
          lineAsked -= before - lineWaiting.length;
          for (const [id, run] of lineRunning) if (book === null || id === book) run.stopped = true;
          return lineView();
        }
        case "enhance_clear":
          if (!lineRunning.size && !lineWaiting.length) {
            lineDone.length = 0;
            lineFailed.length = 0;
            lineAsked = 0;
            lineFinished = 0;
          }
          return lineView();
        case "enhance_small_covers": {
          const view = await libraryView();
          await new Promise((done) => setTimeout(done, 700));
          return ((view?.books as { id: number }[] | undefined) ?? [])
            .filter((b) => b.id % 4 === 0 && !sharpened.has(b.id))
            .map((b) => b.id)
            .slice(0, 14);
        }
        case "book_cover_search": {
          await new Promise((done) => setTimeout(done, 1200));
          const sizes = [
            [1600, 2400, "apple", "us"],
            [1400, 2100, "apple", "gb"],
            [800, 1200, "ol", undefined],
            [128, 192, "gbooks", undefined],
          ] as const;
          return {
            covers: sizes.map(([w, h, kind, store], i) => ({
              key: `${kind}:${i}`,
              w,
              h,
              kind,
              store,
              scan: false,
              mine: false,
              sameIsbn: false,
              thumb: `/dev/thumbs/${args?.id}.jpg`,
              full: `/dev/thumbs/${args?.id}.jpg`,
            })),
            recommended: "apple:0",
            current: { w: 600, h: 900 },
            warnings: [{ code: "sourceKeyRefused", params: { source: "Hardcover" } }],
          };
        }
        case "cancel_book_cover_search":
        case "book_cover_from_web":
        case "book_set_cover":
          return null;
        case "books_to_each": {
          // (one book every 40 ms, as on a slow disk: long enough to stop it)
          const { books, what } = args as { books: { id: number; uuid: string }[]; what: "read" | "unread" | "remove" };
          eachStopped = false;
          const changed: number[] = [];
          const removed: number[] = [];
          let stopped = false;
          for (const [at, book] of books.entries()) {
            if (eachStopped) {
              stopped = true;
              break;
            }
            await new Promise((done) => setTimeout(done, 40));
            if (what === "remove") {
              removedBooks.add(book.id);
              removed.push(book.id);
            } else {
              life.read(book.id, what === "read", null);
              changed.push(book.id);
            }
            emit("books-each", [at + 1, books.length]);
          }
          const view = await libraryView();
          return { changed: ((view?.books ?? []) as { id: number }[]).filter((b) => changed.includes(b.id)), removed, libraryBin: [], failed: [], stopped };
        }
        case "books_edit": {
          // (one book every 40 ms, as `books_to_each`: long enough to see it under "under way" and stop it)
          const { books, change } = args as { books: { id: number }[]; change: Change };
          const lines = new Map((((await libraryView())?.books ?? []) as Book[]).map((b) => [b.id, b]));
          eachStopped = false;
          const changed: Book[] = [];
          let stopped = false;
          for (const [at, { id }] of books.entries()) {
            if (eachStopped) {
              stopped = true;
              break;
            }
            await new Promise((done) => setTimeout(done, 40));
            const book = lines.get(id);
            if (book && !unchanged(book, change, at)) {
              const now = applied(book, change, at);
              manyEdits.set(id, {
                ...manyEdits.get(id),
                tags: now.tags,
                series: now.series,
                seriesIndex: now.seriesIndex,
                authors: now.authors,
                languages: now.languages,
                rating: now.rating,
                fields: now.fields,
              });
              changed.push(now);
            }
            emit("books-each", [at + 1, books.length]);
          }
          return { changed, removed: [], libraryBin: [], failed: [], stopped };
        }
        // a tag renamed, or made one with another (session 36): its books one every 5 ms, stopped as an edit is
        case "tag_renaming":
        case "tag_rename": {
          const [from, to] = [tidyName(String(args?.from ?? "")), tidyName(String(args?.to ?? ""))];
          if (!from || !to || from === to) throw { code: from === to ? "tagSame" : "tagEmpty", detail: to };
          const all = ((await libraryView())?.books ?? []) as Book[];
          const tagged = all.filter((b) => b.tags.includes(from));
          if (cmd === "tag_renaming") return { books: tagged.length, joins: all.filter((b) => b.tags.includes(to)).length };
          eachStopped = false;
          const changed: Book[] = [];
          let stopped = false;
          for (const [at, book] of tagged.entries()) {
            if (eachStopped) {
              stopped = true;
              break;
            }
            await new Promise((done) => setTimeout(done, 5));
            const tags = tagsRenamed(book.tags, from, to) ?? book.tags;
            manyEdits.set(book.id, { ...manyEdits.get(book.id), tags });
            changed.push({ ...book, tags });
            emit("books-each", [at + 1, tagged.length]);
          }
          return { changed, removed: [], libraryBin: [], failed: [], stopped };
        }
        case "cancel_books_to_each":
          eachStopped = true;
          return null;
        case "book_remove":
          removedBooks.add(Number(args?.id));
          return "systemBin";
        case "device_shelf": {
          await new Promise((done) => setTimeout(done, 900));
          const books = await readerShelf();
          const finished = books.flatMap((b) => (b.book !== null && b.read?.status === "read" && heldBooks.find((held) => held.id === b.book)?.read !== "read" ? [b.book] : []));
          for (const id of finished) life.read(id, true, null);
          const marked = finished.length ? linesLocally(((await libraryView())?.books ?? []) as unknown as Book[], await knownReaders(), finished) : [];
          // ?readonly in the address: a reader whose disk refuses to be written to
          return { books, markedRead: finished, latestFirmware: "4.38.23648", marked, writable: !new URLSearchParams(location.search).has("readonly") };
        }
        case "readers_known":
          return knownReaders();
        case "reader_set_owner": {
          const { key, owner } = args as { key: string; owner: string };
          if (owner.trim()) readerOwners.set(key, owner.trim());
          else readerOwners.delete(key);
          return null;
        }
        case "reader_set_color": {
          const { key, color } = args as { key: string; color: string | null };
          if (color) readerColors.set(key, color);
          else readerColors.delete(key);
          return null;
        }
        case "reader_forget":
          readersForgotten.add(String(args?.key));
          return null;
        case "reader_set_address": {
          const { key, address } = args as { key: string; address: string | null };
          if (address) readerAddresses.set(key, address);
          else readerAddresses.delete(key);
          return null;
        }
        case "reader_sync": {
          const { key, on, shelf } = args as { key: string; on: boolean; shelf: string | null };
          const reader = (await knownReaders()).find((r) => r.key === key);
          // (as the Rust side: its settings file is written, except when only the shelf changes)
          const again = on && koboSync.on && shelf === koboSync.shelf;
          if (on && (!koboSync.on || again) && (!servedNow().listening || settings.served.reach !== "network")) throw { code: "servedOff", detail: "" };
          if (koboAsked === "away" && (!on || !koboSync.on || again)) throw { code: "readerNotThere", detail: reader?.name ?? "" };
          koboSync = on ? { on, shelf, asked: koboSync.asked } : { on, shelf: null, asked: null };
          return { ...reader, sync: koboSync };
        }
        case "reader_add": {
          const { name, profile, address } = args as { name: string; profile: string; address: string };
          const reader: KnownReader = { key: `mail:${handAdded.length + 1}`, name, profile, seenAt: "", books: [] };
          handAdded.push(reader);
          readerAddresses.set(reader.key, address);
          return { ...reader, address, mailFormats: mailFormatsOf(profile) };
        }
        case "set_connector":
          settings.connector = args?.connector as ConnectorSettings;
          emit("connector-state", connectorNow());
          return { ...settings };
        case "connector_state":
          return connectorNow();
        case "connector_host":
          return connectorLaunch(String(args?.kind));
        case "connector_listening":
          return [];
        case "connector_answer":
          return null;
        case "set_served": {
          const { served, password } = args as { served: Served; password: string | null };
          if (served.on && !password && !settings.hasServedPassword) throw { code: "servedNoPassword", detail: "" };
          if (password && [...password.trim()].length < 8) throw { code: "servedPasswordShort", detail: "8" };
          settings.served = served;
          settings.hasServedPassword ||= !!password;
          emit("served-state", servedNow());
          return { ...settings };
        }
        case "served_state":
          return servedNow();
        case "served_here":
          servedElsewhere = false;
          emit("served-state", servedNow());
          return servedNow();
        case "set_mail_account": {
          const { account, password } = args as { account: MailAccount | null; password: string | null };
          if (settings.mail?.signIn && mailQuery.has("mailwaits")) await new Promise(() => {});
          settings.mail = account && { ...account, signIn: null };
          settings.hasMailPassword = !!account && (!!password || settings.hasMailPassword);
          settings.hasMailSession = false;
          return { ...settings };
        }
        case "mail_sign_in": {
          const provider = args?.provider as MailSignIn;
          emit("mail-sign-in", `https://sign-in.example.com/${provider}?client_id=armarius&state=dev`);
          const back = await new Promise<boolean>((done) => {
            const timer = mailQuery.has("mailwaits") ? undefined : setTimeout(() => done(true), 4000);
            mailSignInGivenUp = () => {
              clearTimeout(timer);
              done(false);
            };
          });
          mailSignInGivenUp = null;
          if (!back) return null;
          if (mailQuery.has("mailsaysno")) throw { code: "mailSignInRefused", detail: "" };
          mailLeaveTaken = true;
          Object.assign(settings, { mail: signedInAt(provider), hasMailPassword: false, hasMailSession: true });
          return { ...settings };
        }
        case "cancel_mail_sign_in":
          mailSignInGivenUp?.();
          return null;
        // ?mailrefused in the address: the provider refuses the sign-in
        case "check_mail_account":
          await new Promise((done) => setTimeout(done, 1200));
          if (new URLSearchParams(location.search).has("mailrefused")) throw { code: "mailRefused", detail: "" };
          mailAccountReady();
          return null;
        // (a book that has no EPUB is asked about, as a Kindle by mail wants one)
        case "mail_plans": {
          const lines = linesLocally(((await libraryView())?.books ?? []) as unknown as Book[], await knownReaders(), (args?.books as number[]) ?? []);
          return args?.format
            ? []
            : lines
                .filter((b) => b.formats.length && !formatsOf(b).includes("EPUB"))
                .map((b) => ({ book: b.id, title: b.title, kind: "convert", from: b.formats[0], to: "EPUB", why: b.formats[0] === "PDF" ? "pages" : "unreadable" }));
        }
        case "mail_send": {
          mailStopped = false;
          mailAccountReady();
          const lines = linesLocally(((await libraryView())?.books ?? []) as unknown as Book[], await knownReaders(), (args?.books as number[]) ?? []);
          const gone: number[] = [];
          for (const [at, line] of lines.entries()) {
            if (mailStopped) break;
            emit("mail-send", [at, lines.length, line.title]);
            // (?mailslow in the address: a server that takes its time, for the line under way to be looked at)
            await new Promise((done) => setTimeout(done, new URLSearchParams(location.search).has("mailslow") ? 3_600_000 : 2500));
            gone.push(line.id);
          }
          return { sent: gone, bytes: gone.length * 1.4e6, noFormat: [], converted: [], drawnPages: 0, failed: [], cancelled: mailStopped && gone.length < lines.length };
        }
        case "cancel_mail_send":
          mailStopped = true;
          return null;
        case "device_eject":
          await new Promise((done) => setTimeout(done, 700));
          readerGone = true;
          return null;
        case "book_set_read": {
          await libraryView();
          return life.read(args?.id, !!args?.read, (args?.on as string | null) ?? null);
        }
        case "devices":
          return readerGone || new URLSearchParams(location.search).has("noreader")
            ? []
            : [
                {
                  root: "E:\\",
                  transport: "disk",
                  key: "A1-KOBOeReader",
                  name: "Kobo Libra 2",
                  profile: "kobo",
                  recognised: "auto",
                  formats: ["KEPUB", "EPUB", "PDF", "CBZ", "CBR", "MOBI", "TXT", "RTF"],
                  booksFolder: "",
                  firmware: "4.31.19086",
                  freeBytes: 24.6e9,
                  totalBytes: 28.6e9,
                  onDevice: readerBooks,
                },
                {
                  root: "F:\\",
                  transport: "disk",
                  key: "B2-MY READER",
                  name: readerFamily === "generic" ? "MY READER" : (readerProfiles.find((p) => p.id === readerFamily)?.name ?? ""),
                  profile: readerFamily,
                  recognised: readerFamily === "generic" ? "none" : "chosen",
                  formats: readerProfiles.find((p) => p.id === readerFamily)?.formats ?? [],
                  booksFolder: readerFamily === "generic" ? "" : "Books",
                  firmware: null,
                  freeBytes: 3.1e9,
                  totalBytes: 7.4e9,
                  onDevice: [],
                },
                ...(phoneAllowed
                  ? [
                      {
                        root: "mtp:PIXEL0001",
                        transport: "mtp",
                        key: "mtp-18d1-PIXEL0001",
                        name: "Google Pixel 9",
                        profile: "generic",
                        recognised: "none",
                        formats: readerProfiles[3].formats,
                        booksFolder: "Documents",
                        firmware: null,
                        freeBytes: 90e9,
                        totalBytes: 241e9,
                        onDevice: [],
                      },
                    ]
                  : []),
                // a reader that speaks MTP
                {
                  root: "mtp:G000PW1234567890",
                  transport: "mtp",
                  key: "mtp-1949-G000PW1234567890",
                  name: "Kindle Paperwhite",
                  profile: "kindle",
                  recognised: "auto",
                  formats: ["AZW3", "AZW", "MOBI", "PRC", "KFX", "AZW4", "PDF", "TXT"],
                  booksFolder: "documents",
                  firmware: "5.17.1",
                  freeBytes: 12.2e9,
                  totalBytes: 13.1e9,
                  onDevice: [],
                },
              ];
        case "device_profiles":
          return readerProfiles;
        case "convert_plans": {
          const view = await libraryView();
          const formats = args?.root === "E:\\" ? readerProfiles[0].formats : (readerProfiles.find((p) => p.id === readerFamily)?.formats ?? []);
          const target = formats.find((f) => WRITABLE.includes(f));
          const kobo = formats[0] === "KEPUB";
          // (the books asked, as the Rust side does; all of them when none is)
          const asked = args?.books as number[] | undefined;
          const books = ((view?.books ?? []) as { id: number; title: string; formats: string[] }[]).filter((b) => !asked || asked.includes(b.id));
          // a new book on a Kobo goes as a KEPUB, made by Armarius
          const better = kobo
            ? books
                .filter((b) => formatsOf(b).includes("EPUB") && !formatsOf(b).includes("KEPUB") && !readerBooks.includes(b.id))
                .map((b) => ({ book: b.id, title: b.title, kind: "convert", from: "EPUB", to: "KEPUB", why: "better" }))
            : [];
          // a PDF alone: sent as it is, or converted if the user chooses it when sending (a CBZ
          // instead, for a PDF of pictures of pages, on a reader that opens comics)
          const instead = formats.includes("CBZ") ? { instead: "CBZ" } : {};
          const pdfs = target
            ? books
                .filter((b) => formatsOf(b).length === 1 && formatsOf(b)[0] === "PDF")
                .map((b) => ({ book: b.id, title: b.title, kind: "convert", from: "PDF", to: target, why: "pages", ...instead }))
            : [];
          const unreadable = books
            .filter((b) => !formatsOf(b).some((f) => formats.includes(f)))
            .map((b) =>
              target && b.formats.length
                ? { book: b.id, title: b.title, kind: "convert", from: b.formats[0], to: target, why: "unreadable" }
                : { book: b.id, title: b.title, kind: "impossible", why: "noSource" },
            );
          return [...better, ...pdfs, ...unreadable];
        }
        case "convert_offers": {
          const view = await libraryView();
          const book = ((view?.books ?? []) as { id: number; formats: string[] }[]).find((b) => b.id === args?.id);
          if (!book || !book.formats.length) return [];
          const have = formatsOf(book);
          // (a comic has no text: it is made into nothing but, from a CBR, a CBZ of the same pictures)
          const comic = ["CBZ", "CBR"].includes(book.formats[0].toUpperCase());
          const offered = comic ? [] : WRITABLE.filter((f) => !have.includes(f)).map((to) => [book.formats[0], to]);
          // (a lone PDF may be a comic: a CBZ is offered too, as convert/plan.rs does)
          const lonePdf = book.formats[0].toUpperCase() === "PDF" && !have.some((f) => f === "CBZ" || f === "CBR");
          const fromCbr = have.includes("CBR") && !have.includes("CBZ");
          return [...offered, ...(lonePdf ? [["PDF", "CBZ"]] : []), ...(fromCbr ? [["CBR", "CBZ"]] : [])];
        }
        case "convert_book": {
          const id = Number(args?.id);
          // (?pictures: every PDF holds only pictures of pages, as a comic's)
          if (new URLSearchParams(location.search).has("pictures") && args?.from === "PDF" && args?.to !== "CBZ") throw { code: "convertPdfNoText", detail: "" };
          for (const percent of [1, 34, 67, 100]) {
            emit("book-convert", [id, percent]);
            await new Promise((done) => setTimeout(done, 300));
          }
          const made = { format: String(args?.to), from: String(args?.from) };
          convertedFormats.set(id, [...(convertedFormats.get(id) ?? []), made]);
          return {
            book: id,
            file: { name: `book.${made.format.toLowerCase()}`, format: made.format, size: 0.9e6, converted: { from: made.from, engine: "Armarius 0.1.0", date: "" } },
            drawnPages: made.format === "CBZ" && made.from === "PDF" ? 12 : 0,
          };
        }
        case "convert_books": {
          // several books, one after the other: each with how far it is, a Stop between two
          convertStopped = false;
          const to = String(args?.to);
          const chosen = (args?.books as { id: number }[]) ?? [];
          const lines = linesLocally(
            ((await libraryView())?.books ?? []) as unknown as Book[],
            await knownReaders(),
            chosen.map((b) => b.id),
          );
          const made: number[] = [];
          const had: number[] = [];
          let stopped = false;
          for (const [at, line] of lines.entries()) {
            if (convertStopped) {
              stopped = true;
              break;
            }
            if (formatsOf(line).some((f) => f.toUpperCase() === to)) {
              had.push(line.id);
              continue;
            }
            for (const percent of [0, 40, 80]) {
              emit("books-convert", [at, lines.length, line.title, percent]);
              await new Promise((done) => setTimeout(done, 250));
            }
            convertedFormats.set(line.id, [...(convertedFormats.get(line.id) ?? []), { format: to, from: line.formats[0] ?? "EPUB" }]);
            made.push(line.id);
          }
          emit("books-convert", [made.length + had.length, lines.length, "", 100]);
          const changed = lines.filter((l) => made.includes(l.id)).map((l) => ({ ...l, formats: formatsOf(l) }));
          return { changed, had, failed: [], stopped };
        }
        case "cancel_convert":
          convertStopped = true;
          return null;
        case "devices_stuck":
          return new URLSearchParams(location.search).has("stuck") ? ["Kindle Scribe"] : [];
        case "devices_refused":
          return new URLSearchParams(location.search).has("refused")
            ? [
                { name: "Kindle Scribe", why: "denied" },
                { name: "Supernote", why: "held" },
              ]
            : [];
        case "devices_other":
          return phoneAllowed
            ? []
            : [
                {
                  root: "mtp:PIXEL0001",
                  transport: "mtp",
                  key: "mtp-18d1-PIXEL0001",
                  name: "Google Pixel 9",
                  profile: "generic",
                  recognised: "none",
                  formats: [],
                  booksFolder: "Documents",
                  firmware: null,
                  freeBytes: 90e9,
                  totalBytes: 241e9,
                  onDevice: [],
                },
              ];
        case "device_allow":
          phoneAllowed = !!args?.allowed;
          return null;
        case "device_set_profile":
          readerFamily = String(args?.profile) || "generic";
          return null;
        case "device_refresh": {
          await new Promise((done) => setTimeout(done, 900));
          return { sent: [1, 2], bytes: 0, noFormat: [], converted: [], drawnPages: 0, failed: [], cancelled: false };
        }
        case "device_send": {
          await new Promise((done) => setTimeout(done, 900));
          const books = (args?.books as number[]) ?? [];
          readerBooks = [...new Set([...readerBooks, ...books])];
          return { sent: books, bytes: books.length * 1.4e6, noFormat: [], converted: args?.convert || args?.convertPages ? books.slice(0, 1) : [], drawnPages: 0, failed: [], cancelled: false };
        }
        case "device_remove_books": {
          await new Promise((done) => setTimeout(done, 600));
          const paths = (args?.paths as string[]) ?? [];
          for (const path of paths) strangersRemoved.add(path);
          return { removed: paths, failed: [] };
        }
        case "device_add_books": {
          await new Promise((done) => setTimeout(done, 900));
          const paths = (args?.paths as string[]) ?? [];
          // (made the library's for the reader read again; the library shown is not changed here)
          paths.forEach((path, n) => strangersAdded.set(path, 90_000 + strangersAdded.size + n));
          return { report: { added: paths.map((path) => strangersAdded.get(path)), duplicates: [], failed: [], ignored: 0, moved: 0, left: [], books: [] }, missing: [] };
        }
        case "device_remove":
        case "cancel_device_send":
          return null;
        case "opened_files":
          return [];
        case "library_add_look":
          return { books: 2, folders: 0, staying: 0 };
        case "library_add": {
          // (how far it is, as the Rust side tells it)
          for (let done = 0; done <= 6; done += 1) {
            emit("library-add", [done, 6]);
            await new Promise((wait) => setTimeout(wait, 700));
          }
          return {
            added: [1, 2],
            duplicates: [{ file: "C:/Users/me/Downloads/Mort - Terry Pratchett.epub", detail: "Mort" }],
            failed: [],
            ignored: 3,
            moved: 2,
            left: [
              { file: "H:/Pratchett, Terry/Eric - Terry Pratchett.epub", reason: "reader", detail: "" },
              { file: "D:/Documents/Sourcery - Terry Pratchett.epub", reason: "reader", detail: "DATA" },
            ],
            books: ((await libraryView())?.books as unknown[] | undefined)?.slice(0, 2) ?? [],
          };
        }
        case "rescan_library": {
          // (the Rust side tells nothing while it reads: this takes the time a real folder would)
          await new Promise((done) => setTimeout(done, 4000));
          const view = await libraryView();
          const books = view?.books.length ?? 0;
          const left = found.answer("library_found") as { conflicts: { copy: { path: string } }[]; unfinished: { path: string }[] };
          return {
            view: sentView(view),
            report: {
              books,
              added: 0,
              updated: 0,
              removed: 0,
              unreadable: [],
              duplicates: [],
              conflicts: left.conflicts.map((c) => c.copy.path),
              unfinished: left.unfinished.map((u) => u.path),
              thumbsMade: 0,
              thumbsLeft: 0,
              seconds: 0.2,
            },
          };
        }
        case "get_releases":
          return (await readJson("/dev/releases.json")) ?? { units: {}, lastRun: null };
        case "get_settings":
          return { ...settings };
        case "set_watch_frequency":
          settings.watchFrequency = String(args?.frequency);
          return { ...settings };
        case "set_dictionary":
          settings.dictionary = dictionary.on = !!args?.on;
          return { ...settings };
        case "define":
          return dictionary.define(String(args?.word), String(args?.language));
        case "set_google_books_key":
          settings.hasGoogleBooksKey = !!args?.key;
          return { ...settings };
        // "Duplicates": two cases made of the library's first books
        case "duplicates_find": {
          const view = await libraryView();
          const books = ((view?.books as { id: number }[] | undefined) ?? []).filter((b) => !duplicatesGone.has(b.id));
          const twin = (book: unknown, size: number, isbn?: string) => ({ book, files: [{ format: "EPUB", size }], cover: { w: 1200, h: 1800 }, hasDescription: true, isbn });
          if (books.length < 4) return [];
          return [
            { books: [twin(books[2], 3364000, "9780786961368"), twin(books[3], 3364000, "9780786961368")], reasons: ["sameFile"], cautions: ["titlesDiffer"], keep: books[2].id, keepWhy: [] },
            {
              books: [twin({ ...books[0], organized: true, read: "read" }, 2475000), twin({ ...books[0], id: books[1].id, organized: false }, 3170000, "9780316274128")],
              reasons: ["sameIsbn", "sameTitleAuthor"],
              cautions: [],
              keep: books[0].id,
              keepWhy: ["organized", "read"],
            },
            ...(textsCompared && books.length >= 12
              ? [{ books: [twin(books[9], 812000), twin(books[10], 1340000)], reasons: ["sameText"], cautions: ["textTitlesDiffer"], keep: books[10].id, keepWhy: ["cover"] }]
              : []),
          ];
        }
        // Finding: no index here, the window's own plain search answers; the shelves live until
        // the page is closed
        case "library_names":
          return namesLocally(((await libraryView())?.books ?? []) as unknown as Book[], args?.kind as string);
        case "library_facets": {
          const view = await libraryView();
          return facetsLocally((view?.books ?? []) as unknown as Book[], own.answers());
        }
        // The questions of version 0.7, answered as `questions.ts` answers them (the plain
        // search, the index's orders)
        case "library_ask": {
          // (?slowfind=1500 in the address: the answer comes that late, as from a large index)
          const slow = Number(new URLSearchParams(location.search).get("slowfind") ?? 0);
          if (slow > 0) await new Promise((done) => window.setTimeout(done, slow));
          const books = ((await libraryView())?.books ?? []) as unknown as Book[];
          return askedBytes(askLocally(books, await knownReaders(), args?.question as Question, Date.now(), own.answers()));
        }
        case "library_groups": {
          const slow = Number(new URLSearchParams(location.search).get("slowfind") ?? 0);
          if (slow > 0) await new Promise((done) => window.setTimeout(done, slow));
          const books = ((await libraryView())?.books ?? []) as unknown as Book[];
          return groupedBytes(groupsLocally(books, await knownReaders(), args?.question as Question, args?.by as Grouping, Date.now(), own.answers()));
        }
        case "library_lines": {
          const books = ((await libraryView())?.books ?? []) as unknown as Book[];
          return linesLocally(books, await knownReaders(), (args?.ids as number[] | undefined) ?? []);
        }
        case "library_numbers": {
          const wanted = new Set((args?.uuids as string[] | undefined) ?? []);
          const books = ((await libraryView())?.books ?? []) as unknown as Book[];
          return books.flatMap((b) => (b.uuid && wanted.has(b.uuid) ? [[b.uuid, b.id]] : []));
        }
        case "library_series":
          return seriesLocally(((await libraryView())?.books ?? []) as unknown as Book[], args?.question as GroupQuestion);
        case "library_authors":
          return authorsLocally(((await libraryView())?.books ?? []) as unknown as Book[], args?.question as GroupQuestion);
        case "library_tags":
          return tagsLocally(((await libraryView())?.books ?? []) as unknown as Book[], args?.question as GroupQuestion);
        case "shelves":
          return Promise.all(keptShelves.map(shownShelf));
        case "shelf_create": {
          const name = String(args?.name ?? "").trim();
          if (!name) throw { code: "shelfName", detail: "" };
          const shelf: Shelf = {
            id: `shelf-${++shelfCount}`,
            name,
            search: (args?.search as ShelfSearch | null) ?? null,
            pinned: true,
            books: [...((args?.books as number[]) ?? [])],
            created: new Date().toISOString(),
          };
          keptShelves.push(shelf);
          return shownShelf(shelf);
        }
        case "shelf_change": {
          const shelf = keptShelves.find((s) => s.id === args?.id);
          if (!shelf) throw { code: "shelfMissing", detail: "" };
          const change = (args?.change ?? {}) as { name?: string; pinned?: boolean; search?: ShelfSearch };
          if (change.name?.trim()) shelf.name = change.name.trim();
          if (change.pinned !== undefined) shelf.pinned = change.pinned;
          if (change.search && shelf.search) shelf.search = change.search;
          return shownShelf(shelf);
        }
        case "shelf_put": {
          const shelf = args?.id === TO_READ && args?.on ? life.toRead() : keptShelves.find((s) => s.id === args?.id);
          if (!shelf) throw { code: "shelfMissing", detail: "" };
          if (shelf.search) throw { code: "shelfSmart", detail: "" };
          const books = (args?.books as number[]) ?? [];
          shelf.books = args?.on ? [...shelf.books, ...books.filter((id) => !shelf.books.includes(id))] : shelf.books.filter((id) => !books.includes(id));
          return shownShelf(shelf);
        }
        case "shelf_remove":
          keptShelves.splice(0, keptShelves.length, ...keptShelves.filter((s) => s.id !== args?.id));
          return "systemBin";
        case "duplicates_apart":
          for (const id of args?.ids as number[]) duplicatesGone.add(id);
          return null;
        // Reading: the memory is kept in this browser, so that closing the page and coming back
        // finds the tabs and the pages again; the books are public/dev/books/sample.<format>
        // (?hostile in the address: a book whose pages try to run code)
        case "reading_memory":
          return readingNotes();
        case "reading_save_tabs":
          return keepReading({ tabs: args?.tabs, active: args?.active ?? null });
        case "reading_save_place": {
          const notes = readingNotes();
          return keepReading({ places: { ...(notes.places as object), [String(args?.book)]: { ...(args?.place as object), at: new Date().toISOString() } } });
        }
        case "reading_save_look":
          return keepReading({ look: args?.look });
        case "system_fonts":
          return ["Arial", "Cambria", "Candara", "Comic Sans MS", "Constantia", "Courier New", "Garamond", "Georgia", "Palatino Linotype", "Segoe UI", "Times New Roman", "Verdana"];
        case "reading_save_book":
          return keepReading({ books: { ...(readingNotes().books as object), [String(args?.key)]: args?.book } });
        // (?rtl in the address: the comic's own details say from right to left)
        case "reading_hints":
          return { direction: new URLSearchParams(location.search).has("rtl") ? "rtl" : null };
        case "book_file": {
          const hostile = new URLSearchParams(location.search).has("hostile");
          // (a CBR is given as the zip of its pictures, as the program gives it)
          const sample = String(args?.format).toLowerCase() === "cbr" ? "cbz" : String(args?.format).toLowerCase();
          const res = await fetch(hostile ? "/dev/books/hostile.epub" : `/dev/books/sample.${sample}`);
          if (!res.ok || res.headers.get("content-type")?.includes("text/html")) throw { code: "bookFileMissing", detail: String(args?.format) };
          return res.arrayBuffer();
        }
        case "book_mark_reading": {
          const view = await libraryView();
          const book = (view?.books as { id: number }[] | undefined)?.find((b) => b.id === args?.id);
          if (!book) throw { code: "bookNotInLibrary", detail: String(args?.id) };
          // (a book read already stays so; one that becomes read is given today)
          if ((book as unknown as Book).read === "read") return book;
          return Number(args?.percent) >= 99 ? life.read(book.id, true, today()) : { ...book, read: "reading" };
        }
        case "overlaps_find": {
          textsCompared = true;
          const view = await libraryView();
          const books = (view?.books as { id: number }[] | undefined) ?? [];
          for (const done of [0, 400, 900, 1300, 1704]) {
            emit("overlaps", [done, 1704]);
            await new Promise((over) => setTimeout(over, 350));
          }
          if (books.length < 12) return { wholes: [], compared: books.length, skipped: 0 };
          return {
            wholes: [
              {
                book: books[4],
                parts: [
                  {
                    book: books[5],
                    share: 0.91,
                    ofWhole: 0.34,
                    sameText: false,
                    names: ["The Clock That Waited", "Brass Lungs", "A Key for Sunday", "The Winding", "Half Past Nothing", "Little Gears"],
                  },
                  { book: books[6], share: 0.78, ofWhole: 0.27, sameText: false, names: ["The Caverns of Brass"] },
                  { book: books[7], share: 0.42, ofWhole: 0.11, sameText: false, names: [] },
                ],
              },
              { book: books[9], parts: [{ book: books[10], share: 0.97, ofWhole: 0.95, sameText: true, names: [] }] },
            ],
            compared: books.length - 11,
            skipped: 11,
          };
        }
        case "cancel_overlaps":
          return null;
        // One book, its files, its folder (session 39): two books compared and made one, a file
        // attached, every folder renamed
        case "books_compare": {
          const books = ((await libraryView())?.books ?? []) as { id: number; title: string; authors: string[]; series?: string | null; formats: string[]; hasCover?: boolean }[];
          const keep = books.find((b) => b.id === Number(args?.keep));
          const other = books.find((b) => b.id === Number(args?.other));
          if (!keep || !other) throw { code: "bookNotInLibrary", detail: String(args?.other) };
          return {
            keep,
            other,
            fields: [
              { name: "title", keep: keep.title, other: `${other.title} (a novel)`, proposed: "keep" },
              { name: "publisher", keep: "Gollancz", other: "Corgi", proposed: "other" },
              { name: "published", keep: "1987-11-12", proposed: "keep" },
              { name: "reading", other: { status: "read", date: "2026-03-02" }, proposed: "other" },
              { name: "tags", keep: ["Fantasy", "Discworld"], other: ["Humour"], proposed: "keep" },
            ],
            same: 6,
            formats: other.formats.length ? other.formats : ["AZW3"],
            covers: !!keep.hasCover && !!other.hasCover,
            coverProposed: "keep",
          };
        }
        case "books_merge": {
          const keep = Number(args?.keep);
          const others = (args?.others as { id: number }[]).map((o) => o.id);
          for (const id of [keep, ...others]) duplicatesGone.add(id);
          for (const id of others) removedBooks.add(id);
          const book = ((await libraryView())?.books as { id: number }[] | undefined)?.find((b) => b.id === keep);
          return { book, formats: ["AZW3"], gone: others, libraryBin: 0 };
        }
        case "book_attach": {
          const id = Number(args?.id);
          const book = ((await libraryView())?.books as { id: number; formats: string[] }[] | undefined)?.find((b) => b.id === id);
          if (!book) throw { code: "bookNotInLibrary", detail: String(id) };
          const format = (String(args?.path).split(".").pop() ?? "").toUpperCase();
          const there = book.formats.includes(format);
          if (there && !args?.replace) throw { code: "formatThere", detail: format };
          if (!there) manyEdits.set(id, { ...manyEdits.get(id), formats: [...book.formats, format] });
          return { book: ((await libraryView())?.books as { id: number }[]).find((b) => b.id === id), format, replaced: there };
        }
        // a file exported from Goodreads (`folder/readings/`): seven books of the library, one more once the BnF is asked
        case "readings_look": {
          const books = ((await libraryView())?.books ?? []) as Book[];
          // (without a file: the user's shelves at Hardcover)
          const asked = args?.path === null;
          if (args?.online || asked)
            for (let done = 0; done <= 16; done += 8) {
              emit("readings-look", [done, 16]);
              await new Promise((over) => setTimeout(over, 700));
            }
          const found = books.slice(45, args?.online ? 53 : 52).map((b, n) => ({
            id: b.id,
            uuid: b.uuid ?? "",
            title: b.title,
            authors: b.authors,
            status: n === 1 ? "reading" : n === 4 || n === 5 || n === 6 ? null : "read",
            aside: n === 4 || n === 6,
            toRead: n === 5,
            finished: n === 0 ? ["2024-08-02", "2026-03-14"] : n === 2 ? ["2025-11-30"] : [],
            rating: n === 0 ? 4.5 : n === 4 ? 2 : null,
            by: n === 7 ? "original" : "title",
            sure: n !== 3 && n !== 6,
            begun: n === 6,
            from: n === 7 ? ["Titre traduit (1/2)", "Titre traduit (2/2)"] : [n === 3 ? `${b.title}: A Companion` : `${b.title} (A Series, #${n + 1})`],
          }));
          const missing = [
            { title: "Un livre emprunté", author: "Durand Zoé" },
            { title: "Un autre livre", author: "Durand Zoé" },
          ];
          return {
            kind: asked ? "hardcover" : "goodreads",
            lines: 12,
            found,
            same: 2,
            missing,
            left: { reviews: 4, shelves: asked ? 0 : 7 },
            rounded: asked ? 0 : 1,
            askable: args?.online || asked ? 0 : 2,
            unanswered: false,
            stopped: false,
          };
        }
        // what Hardcover would be told, one of each kind
        case "readings_send_look": {
          for (let done = 0; done <= 16; done += 8) {
            emit("readings-look", [done, 16]);
            await new Promise((over) => setTimeout(over, 700));
          }
          const books = ((await libraryView())?.books ?? []) as Book[];
          const told = [
            { status: "read", rating: 4.5, finished: ["2024-08-02", "2026-03-14"], there: null },
            { status: "read", rating: null, finished: ["2025-11-30"], there: "reading" },
            { status: "reading", rating: null, finished: [], there: "toRead" },
            { status: "toRead", rating: null, finished: [], there: null },
            { status: null, rating: 3, finished: [], there: "read" },
            { status: "aside", rating: null, finished: [], there: "reading" },
          ];
          return { books: told.map((one, n) => ({ id: books[45 + n].id, title: books[45 + n].title, ...one })), same: 12, missing: 3 };
        }
        case "readings_send": {
          const all = (args?.books as unknown[]).length;
          for (let done = 0; done < all; done++) {
            emit("readings-send", [done, all]);
            await new Promise((over) => setTimeout(over, 500));
          }
          return { sent: all, failed: 0, stopped: false, dated: [] };
        }
        case "cancel_readings_look":
          return null;
        case "readings_bring": {
          const changed = (args?.books as Parameters<LifeStandIn["bring"]>[0][]).map((said) => life.bring(said));
          return { changed, removed: [], libraryBin: [], failed: [], stopped: false };
        }
        case "folders_rename_plan": {
          const books = ((await libraryView())?.books ?? []) as { id: number; title: string; authors: string[] }[];
          const move = (b: { id: number; title: string; authors: string[] }) => ({
            id: b.id,
            title: b.title,
            from: `${b.authors[0] ?? "Unknown"}/${b.title} (${b.id})`,
            to: `${b.authors[0] ?? "Unknown"}/${b.title}`,
          });
          const cannot = books.slice(0, 3).map((b, n) => ({ ...move(b), why: ["tooLong", "sameName", "inUse"][n] }));
          const moving = books.slice(3);
          return { books: books.length, folders: moving.length, examples: moving.slice(0, 10).map(move), cannot, calibre: true };
        }
        case "folders_rename": {
          const books = ((await libraryView())?.books ?? []) as { id: number; title: string; authors: string[] }[];
          const moving = books.slice(3);
          renameStopped = false;
          let done = 0;
          for (; done < moving.length && !renameStopped; done += 10) {
            emit("folders-rename", [done, moving.length]);
            await new Promise((over) => setTimeout(over, 60));
          }
          const renamed = Math.min(done, moving.length);
          return {
            renamed,
            cannot: books.slice(0, 1).map((b) => ({ id: b.id, title: b.title, from: `${b.authors[0]}/${b.title} (${b.id})`, to: `${b.authors[0]}/${b.title}`, why: "inUse" })),
            stopped: renameStopped,
          };
        }
        case "cancel_folders_rename":
          renameStopped = true;
          return null;
        case "book_own_covers": {
          const done = sharpened.has(Number(args?.id));
          return {
            cover: done ? { w: 1467, h: 2200, enhancedFrom: { w: 600, h: 900 } } : { w: 600, h: 900 },
            // (one cover in reserve for every book, until it is deleted: "Delete" can be seen)
            spares: sparesGone.has(Number(args?.id)) ? [] : [{ name: "extras/cover-reserve.jpg", thumb: `${args?.id}.jpg`, w: 600, h: 900, version: 1 }],
          };
        }
        case "book_delete_cover": {
          if (args?.spare) sparesGone.add(Number(args?.id));
          const view = await libraryView();
          return { book: (view?.books ?? []).find((b) => b.id === Number(args?.id)), gone: "systemBin" };
        }
        case "book_spare_cover":
          return (await fetch(`/dev/thumbs/${args?.id}.jpg`)).arrayBuffer();
        case "book_use_spare":
          sharpened.delete(Number(args?.id));
          return null;
        case "book_cover_reserve":
          return null;
        case "check_google_books_key":
        case "check_hardcover_token":
          await new Promise((done) => setTimeout(done, 600));
          return true;
        case "set_hardcover_token":
          settings.hardcoverKeySaved = settings.hardcoverShelves = !!args?.token;
          settings.hasHardcoverToken = settings.hardcoverKeySaved || settings.hardcoverSignedIn;
          return { ...settings };
        case "hardcover_sign_in": {
          // the reader "approves" in their browser after a few seconds, unless they give up first
          emit("hardcover-sign-in", "https://hardcover.app/oauth2/authorize?client_id=armarius&state=dev");
          const approved = await new Promise<boolean>((done) => {
            const timer = setTimeout(() => done(true), 4000);
            signInGivenUp = () => {
              clearTimeout(timer);
              done(false);
            };
          });
          signInGivenUp = null;
          if (approved) Object.assign(settings, { hardcoverSignedIn: true, hardcoverAccount: "lectrice", hardcoverSignInEnded: false, hasHardcoverToken: true, hardcoverShelves: true });
          return { ...settings };
        }
        case "cancel_hardcover_sign_in":
          signInGivenUp?.();
          return null;
        case "hardcover_sign_out":
          Object.assign(settings, { hardcoverSignedIn: false, hardcoverAccount: null, hasHardcoverToken: settings.hardcoverKeySaved, hardcoverShelves: settings.hardcoverKeySaved });
          return { ...settings };
        case "set_preferred_store":
          settings.preferredStore = (args?.store as string | null) ?? null;
          return { ...settings };
        case "apple_offer":
          // The browser test mode cannot reach Apple: every store has the book, at a made-up price.
          return { store: "apple", title: args?.title, url: `https://books.apple.com/${args?.storefront}`, formattedPrice: args?.storefront === "us" ? "$11.99" : "9,99 €" };
        case "sort_batches": {
          const b = sortOpened ? await loadSortBatch() : null;
          if (!b) return [];
          const validated = Object.values(b.choices).filter((c) => c.status === "validated").length;
          const applied = Object.values(b.choices).filter((c) => c.status === "applied").length;
          return [
            {
              id: b.id,
              name: b.name,
              source: b.source,
              openedAt: b.openedAt || Date.now() / 1000,
              books: b.batch.books.length,
              validated,
              applied,
              flagged: b.batch.books.filter((x) => x.flags.length).length,
              kind: (b as { kind?: string }).kind,
            },
          ];
        }
        case "sort_open_batch":
        case "sort_batch": {
          sortOpened = true;
          const again = structuredClone(await loadSortBatch());
          setTimeout(() => {
            const book = assistant.speakAgain(sortBatch as unknown as ReviewBatch | null);
            if (book !== null) emit("sort-batch-changed", [sortBatch?.id, book]);
          }, 8000);
          // (a batch made in the app stays one when it is read again)
          return again && sortCollected ? Object.assign(again, sortCollected) : again;
        }
        case "sort_set_choice": {
          const b = await loadSortBatch();
          if (b) b.choices[String(args?.book)] = args?.choice as { status: string };
          return null;
        }
        case "sort_collect": {
          // each book looked up in half a second, said as the Rust side says it (long enough to
          // leave the page for the Library and come back while it goes on)
          const asked = (args?.books as number[] | undefined) ?? [];
          collectStopped = false;
          for (let done = 1; done <= asked.length; done++) {
            await new Promise((later) => setTimeout(later, 500));
            if (collectStopped) throw { code: "cancelled", detail: "" };
            emit("sort-collect", [done, asked.length, `Book ${asked[done - 1]}`]);
          }
          sortOpened = true;
          const made = structuredClone(await loadSortBatch());
          if (made) {
            made.name = String(args?.name);
            // what a refused key looks like
            made.warnings = [{ code: "sourceKeyRefused", params: { source: "Hardcover" } }];
            // a batch made in the app: its books are the library's, and each was timed
            sortCollected = { name: made.name, libraryIds: true };
            Object.assign(made, {
              libraryIds: true,
              timings: Object.fromEntries(
                made.batch.books.map((b) => [
                  String(b.id),
                  {
                    seconds: 12.4,
                    sources: [
                      ["ISFDB", 3.1],
                      ["Apple Books", 4.2],
                      ["Open Library", 2],
                      ["Google Books", 1.1],
                      ["Wikipedia", 2],
                    ],
                  },
                ]),
              ),
            });
          }
          return made;
        }
        case "cancel_sort_collect":
          collectStopped = true;
          return null;
        // one book in five has a summary naming Krynn
        case "book_about_texts": {
          const view = await libraryView();
          return Object.fromEntries((view?.books ?? []).filter((b) => b.id % 5 === 0).map((b) => [String(b.id), "An adventure in the world of Krynn, from the Dragonlance saga."]));
        }
        // the sources list one book in seven under any name (none for "nothing")
        case "find_series_online": {
          await new Promise((done) => setTimeout(done, 1200));
          const view = await libraryView();
          const name = String(args?.name);
          if (name.toLowerCase() === "nothing") return { sources: [], matches: [], failed: [] };
          const books = (view?.books ?? []).filter((b) => b.id % 7 === 0) as unknown as { id: number; title: string }[];
          return {
            sources: [{ source: "wikidata", name, url: "https://www.wikidata.org/wiki/Q746244", listed: 133 }],
            matches: books.map((b) => ({ book: b.id, source: "wikidata", title: b.title })),
            failed: name.toLowerCase().includes("fail") ? ["hardcover"] : [],
          };
        }
        case "sort_remove_batch":
          sortOpened = false;
          return null;
        case "sort_apply": {
          const b = await loadSortBatch();
          const applied: { book: number; fields: string[]; cover: boolean; folder: string }[] = [];
          for (const [book, choice] of Object.entries(b?.choices ?? {})) {
            if (choice.status !== "validated") continue;
            choice.status = "applied";
            applied.push({ book: Number(book), fields: ["title"], cover: true, folder: "" });
          }
          if (applied.length) assistant.keepOrder(b as unknown as ReviewBatch | null);
          return { applied, failed: [] };
        }
        case "sort_revert": {
          const b = await loadSortBatch();
          const choice = b?.choices[String(args?.book)];
          if (choice) choice.status = "pending";
          return null;
        }
        case "plugin:dialog|message": {
          // a question of the application (see dialogs.ts), asked with the browser's own box
          const yes = window.confirm(String(args?.message));
          // (buttons of its own: the label of the one pressed, as the plugin answers)
          const own = (args?.buttons as { OkCancelCustom?: [string, string] } | undefined)?.OkCancelCustom;
          if (own) return yes ? own[0] : own[1];
          return args?.buttons === "YesNo" ? (yes ? "Yes" : "No") : yes ? "Ok" : "Cancel";
        }
        case "plugin:dialog|save":
          return `C:/Users/me/Documents/${(args?.options as { defaultPath?: string } | undefined)?.defaultPath ?? "file"}`;
        // "My setup" (`setup.ts`): kept in the page, for whoever looks at it to read
        case "setup_save":
          sessionStorage.setItem("armarius.dev.setup", String(args?.text));
          return args?.path;
        case "plugin:dialog|open": {
          // the browser cannot pick a file or a folder: pretend one was chosen
          const options = args?.options as { multiple?: boolean; filters?: unknown[] } | undefined;
          if (JSON.stringify(options?.filters ?? "").includes("csv")) return "C:/Users/me/Downloads/Biblio_export.csv";
          return options?.multiple ? [options.filters ? "C:/Users/me/Downloads/book.mobi" : "C:/Users/me/Downloads/books"] : "C:/test/work-pratchett";
        }
        // "Check now": ten series checked one after the other, which "Stop" stops
        case "check_releases": {
          if (!args?.force || releasesRun) return false;
          const run = { stopped: false };
          releasesRun = run;
          void (async () => {
            const names = ["Discworld", "The Expanse", "Earthsea", "Dune", "Foundation", "Hyperion", "Culture", "Vorkosigan", "Wayfarers", "Murderbot"];
            let done = 0;
            for (const current of names) {
              if (run.stopped) break;
              emit("releases", { kind: "progress", done, total: names.length, current });
              await new Promise((wait) => setTimeout(wait, 1200));
              done += 1;
            }
            releasesRun = null;
            emit("releases", { kind: "done", summary: { startedAt: 0, finishedAt: 0, checked: done, notFound: 0, errors: 0, cancelled: run.stopped } });
          })();
          return true;
        }
        case "cancel_releases":
          if (releasesRun) releasesRun.stopped = true;
          return null;
      }
      if (cmd === "plugin:event|listen") {
        const handler = Number(args?.handler);
        const event = String(args?.event);
        listeners.set(event, (listeners.get(event) ?? new Set()).add(handler));
        return handler;
      }
      if (cmd === "plugin:event|unlisten") {
        listeners.get(String(args?.event))?.delete(Number(args?.eventId));
        return null;
      }
      if (cmd.startsWith("plugin:event|")) return next++;
      // (what was made of the books, held for the answer)
      if (!cmd.startsWith("plugin:")) await libraryView();
      const ofLife = life.answer(cmd, args);
      if (ofLife !== undefined) return ofLife;
      if (cmd === "set_computer_name") computerName = String(args?.name).trim() || "Desk";
      if (cmd === "set_computer_name" || cmd === "computer") return { id: "0123456789abcdef", name: computerName };
      const ofPeople = people.answer(cmd, args);
      if (cmd === "set_person") {
        settings.person = people.person;
        emit("library-changed", { whole: true });
        return { ...settings };
      }
      if (ofPeople !== undefined) return ofPeople;
      throw { code: "internal", detail: `command not available outside the app: ${cmd}` };
    },
    convertFileSrc: (path) => `/dev/thumbs/${path.split(/[\\/]/).pop()}`,
    transformCallback: (cb) => {
      const id = next++;
      callbacks.set(id, cb as (event: unknown) => void);
      return id;
    },
    unregisterCallback: () => {},
  };

  // The journal of gestures (`folder/undo.rs`), as this page keeps it: each gesture keeps what the
  // books, the bin and the shelves were before it and after it, and Ctrl+Z puts the first back
  // (one book every 40 ms when there are several, to see it under "under way" and stop it).
  type Snapshot = {
    reading: typeof lifeEdits;
    life: ReturnType<LifeStandIn["kept"]>;
    removed: Set<number>;
    edits: Map<number, { title: string; authors: string[] }>;
    many: Map<number, Record<string, unknown>>;
    fields: Field[];
    shelves: Shelf[];
  };
  const snapshot = (): Snapshot => ({
    reading: new Map(lifeEdits),
    life: life.kept(),
    removed: new Set(removedBooks),
    edits: new Map(bookEdits),
    many: new Map(manyEdits),
    fields: own.kept(),
    shelves: keptShelves.map((s) => ({ ...s, books: [...s.books] })),
  });
  const restore = (s: Snapshot) => {
    removedBooks.clear();
    for (const id of s.removed) removedBooks.add(id);
    lifeEdits.clear();
    for (const [id, edit] of s.reading) lifeEdits.set(id, edit);
    life.restore(s.life);
    bookEdits.clear();
    for (const [id, edit] of s.edits) bookEdits.set(id, edit);
    manyEdits.clear();
    for (const [id, edit] of s.many) manyEdits.set(id, edit);
    own.all = s.fields.map((field) => ({ ...field }));
    keptShelves.splice(0, keptShelves.length, ...s.shelves.map((shelf) => ({ ...shelf, books: [...shelf.books] })));
  };
  type Gesture = { number: number; what: { kind: string; count: number; name: string }; ids: number[]; before: Snapshot; after: Snapshot; done: boolean; backAs: number };
  const gestures: Gesture[] = [];
  // (done again: the last one taken back)
  const inTurn = (back: boolean) => (back ? [...gestures].reverse() : [...gestures].sort((a, b) => b.backAs - a.backAs));
  let turnStopped = false;
  /** What a command does as a gesture of the journal, or null when it is none. */
  const gestureOf = async (cmd: string, args: Record<string, unknown> = {}): Promise<{ kind: string; ids: number[]; name: string } | null> => {
    const titleOf = async (id: number) => (((await libraryView())?.books ?? []) as { id: number; title: string }[]).find((b) => b.id === id)?.title ?? "";
    const id = Number(args.id);
    const ofLife = life.gesture(cmd, args);
    if (ofLife) return { kind: ofLife, ids: [id], name: await titleOf(id) };
    switch (cmd) {
      case "book_update":
        return { kind: "edit", ids: [id], name: (args.edit as { title: string }).title };
      case "book_set_cover":
      case "book_cover_from_web":
      case "book_use_spare":
        return { kind: "cover", ids: [id], name: await titleOf(id) };
      case "book_delete_cover":
        return { kind: "coverDeleted", ids: [id], name: await titleOf(id) };
      case "book_set_read":
        return { kind: args.read ? "read" : "unread", ids: [id], name: await titleOf(id) };
      case "book_remove":
        return { kind: "remove", ids: [id], name: await titleOf(id) };
      case "books_to_each":
      case "books_edit": {
        const ids = (args.books as { id: number }[]).map((b) => b.id);
        return { kind: cmd === "books_edit" ? "editMany" : String(args.what), ids, name: ids.length === 1 ? await titleOf(ids[0]) : "" };
      }
      case "tag_rename":
        return { kind: "tagRenamed", ids: [], name: tidyName(String(args.to)) };
      case "shelf_put":
        return { kind: args.on ? "shelfOn" : "shelfOff", ids: (args.books as number[]) ?? [], name: keptShelves.find((s) => s.id === args.id)?.name ?? "" };
      case "books_merge":
        return { kind: "merge", ids: [Number(args.keep), ...(args.others as { id: number }[]).map((o) => o.id)], name: await titleOf(Number(args.keep)) };
      case "book_attach":
        return { kind: "attach", ids: [id], name: await titleOf(id) };
      case "calibre_columns_bring":
        return { kind: "columnsBrought", ids: [], name: "" };
      case "field_remove":
        return { kind: "fieldRemoved", ids: [], name: own.fields().find((field) => field.id === args.id)?.name ?? "" };
      case "folders_rename":
        return { kind: "rename", ids: (((await libraryView())?.books ?? []) as { id: number }[]).slice(3).map((b) => b.id), name: "" };
    }
    return null;
  };
  const answer = w.__TAURI_INTERNALS__.invoke;
  w.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
    if (cmd === "gesture_last") {
      const found = inTurn(!!args?.back).find((g) => g.done === !!args?.back);
      return found ? { number: found.number, what: found.what } : null;
    }
    if (cmd === "cancel_gesture_turn") {
      turnStopped = true;
      return null;
    }
    if (cmd === "gesture_turn") {
      const back = !!args?.back;
      const number = args?.number as number | null;
      const found = inTurn(back).find((g) => g.done === back && (number === null || g.number === number));
      const none = { number: null, what: null, count: 0, changed: [], gone: [], shelves: false, left: [], kept: false, stopped: false };
      if (!found) return none;
      if (notItsTurn(gestures, found, back)) return { ...none, number: found.number, what: found.what, left: [{ title: found.what.name, error: { code: "changedSince", detail: found.what.name } }] };
      turnStopped = false;
      if (found.ids.length > 1)
        for (const [at] of found.ids.entries()) {
          await new Promise((done) => setTimeout(done, 40));
          emit("gesture-turning", [at + 1, found.ids.length]);
          if (turnStopped) break;
        }
      restore(back ? found.before : found.after);
      found.done = !back;
      if (back) found.backAs = 1 + Math.max(...gestures.map((g) => g.backAs));
      const books = ((await libraryView())?.books ?? []) as { id: number }[];
      const changed = books.filter((b) => found.ids.includes(b.id));
      const gone = found.ids.filter((id) => !books.some((b) => b.id === id));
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
    const gesture = await gestureOf(cmd, args);
    if (!gesture) return answer(cmd, args);
    const before = snapshot();
    const result = await answer(cmd, args);
    // (an edit of several books notes the books it changed, as the Rust side does: not those it left as they were, nor those after a Stop)
    if (cmd === "books_edit" || cmd === "tag_rename") gesture.ids = (result as { changed: { id: number }[] }).changed.map((b) => b.id);
    if (cmd === "calibre_columns_bring") {
      const now = snapshot().many;
      gesture.ids = [...now.keys()].filter((id) => now.get(id) !== before.many.get(id));
    }
    if (!gesture.ids.length && cmd !== "field_remove") return result;
    // a gesture made drops those taken back; the journal keeps fifty
    gestures.splice(0, gestures.length, ...gestures.filter((g) => g.done).slice(-49));
    gestures.push({
      number: (gestures[gestures.length - 1]?.number ?? 0) + 1,
      what: { kind: gesture.kind, count: gesture.kind === "fieldRemoved" ? 1 : gesture.ids.length, name: gesture.name },
      ids: gesture.ids,
      before,
      after: snapshot(),
      done: true,
      backAs: 0,
    });
    return result;
  };
}
