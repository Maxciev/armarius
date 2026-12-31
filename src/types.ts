import type { Field, FieldChanges, FieldKind, FieldValues } from "./ownFields";
import type { Served } from "./served";

export interface CustomSeries {
  label: string;
  name: string;
  value: string;
  index: number | null;
}

export interface Book {
  id: number;
  title: string;
  sort: string;
  authors: string[];
  authorSort: string;
  series: string | null;
  /** Its number in the series. Null: in no series, or in one without a number (it is not the first). */
  seriesIndex: number | null;
  customSeries: CustomSeries[];
  tags: string[];
  languages: string[];
  formats: string[];
  pubdate: string | null;
  added: string | null;
  rating: number | null;
  hasCover: boolean;
  /** The file of the cover's thumbnail, in `thumbsDir`. Absent: the book has no thumbnail. */
  thumb?: string | null;
  hasComments: boolean;
  path: string;
  uuid: string | null;
  /** Absent for a book not begun. */
  read?: "reading" | "read" | "aside";
  /** The last day it was finished, when one is known. */
  finished?: string;
  /** The user validated this book's details in "To organize". */
  organized?: boolean;
  /** What it holds in the library's own fields (`ownFields.ts`); absent when none is filled. */
  fields?: FieldValues;
}

/** What came, changed or went in the library folder from outside Armarius ("library-changed"). */
export interface LibraryChanged {
  /** Books that came, or whose card, cover or folder changed. */
  books: Book[];
  /** Numbers of the books that left. */
  gone: number[];
  /** The whole folder was read: the whole library is to be asked again. */
  whole: boolean;
  /** How many books two computers had changed at once, put together without asking; absent for none. */
  merged?: number;
  /** How many copies left by a sync tool are newly the user's to settle; absent for none. */
  left?: number;
}

/**
 * Whether the library folder is watched, and if not why: in the library's view, and sent again
 * ("library-watch") each time it changes.
 */
export interface WatchState {
  /** What changes in the folder from outside Armarius shows by itself. */
  watched: boolean;
  /**
   * Why it is not watched: "watchRefused" (the system would not watch it), "libraryUnreachable"
   * (the folder cannot be reached, or went while watched). Absent while it is watched.
   */
  notWatched?: { code: string; detail: string };
  /**
   * The last reading of what changed failed: it is tried again, after a wait that grows. Absent
   * once a reading succeeds.
   */
  readingFailed?: { code: string; detail: string };
}

export interface LibraryView {
  /** Armarius's library folder. */
  folder: string;
  folderReachable: boolean;
  importedAt: number;
  thumbsDir: string;
  /**
   * How many books the library holds when it was opened. Not the books themselves (session 26 of
   * the audit): each page asks the index for those it shows.
   */
  books: number;
  loadMs: number;
  /**
   * The folder had to be read again to open the library (the first opening after an update) and
   * that reading failed: the books shown are those the index already held. Absent otherwise.
   */
  readingFailed?: unknown;
  /**
   * The index could not be opened (damaged, or not a database): it was set aside under another
   * name and made again from the folder ("indexRemade", the name given in the detail). Absent
   * otherwise.
   */
  indexRemade?: { code: string; detail: string };
  /** Whether the folder is watched: given when the library is opened or read again. */
  watch?: WatchState;
  /**
   * The folder is being taken in (the library sent at the start of `library_adopt`): its books
   * come as their cards are written, after those shown; what would write in it waits.
   */
  takingIn?: boolean;
  /** The taking in of the folder stopped before its end (Armarius was closed meanwhile): choosing the folder again goes on. */
  takenInPart?: boolean;
}

/** How far a reading of the folder made to open the library has gone ("library-reading" events). */
export interface ReadingProgress {
  /**
   * In this order: "opening": the index opened (and, after an update, made ready); "folders": the
   * authors' folders looked through; "books": the folders found (`total`); "cards": the cards
   * read; "writing": the books written into the index; "order": the index put in order (the lists
   * of titles, authors and series); "covers": the thumbnails made. "opening" and "order" have no
   * count.
   */
  step: "opening" | "folders" | "books" | "cards" | "writing" | "order" | "covers";
  done: number;
  total: number;
}

/** Thumbnails made after the library opened ("thumbnails-made" events): so far, out of how many. */
export interface ThumbsMade {
  done: number;
  total: number;
}

export type VolumeStatus = "owned" | "missing" | "upcoming";

export interface Volume {
  position: number;
  title: string;
  date: string | null;
  year: number | null;
  url: string | null;
  status: VolumeStatus;
  ownedBookId: number | null;
  firstSeen: number;
  extra: boolean;
  publisher: string | null;
  isbn: string | null;
  /** Who wrote it, when the source says (older results may lack it). */
  authors?: string[];
  /** The second source that lists it, when the one whose list is followed does not. */
  addedBy?: string | null;
}

export interface UnitResult {
  key: string;
  series: string;
  cycle: string | null;
  status: "ok" | "notFound" | "error";
  source: string | null;
  sourceName: string | null;
  sourceUrl: string | null;
  error: string | null;
  checkedAt: number;
  firstCheckedAt: number;
  byCycle: boolean;
  volumes: Volume[];
}

export interface RunSummary {
  /** Hardcover refused the key: the check went on without it. */
  keyRefused?: string | null;
  startedAt: number;
  finishedAt: number;
  checked: number;
  notFound: number;
  errors: number;
  cancelled: boolean;
  /** Volumes not owned this check saw for the first time, in series checked before. */
  found?: number;
}

export interface ReleaseStore {
  units: Record<string, UnitResult>;
  lastRun: RunSummary | null;
}

export type WatchEvent = { kind: "progress"; done: number; total: number; current: string } | { kind: "unit"; unit: UnitResult } | { kind: "done"; summary: RunSummary };

export type WatchFrequency = "daily" | "weekly" | "monthly" | "off";

export interface Settings {
  hasHardcoverToken: boolean;
  hardcoverTokenFromEnv: boolean;
  /** True when a personal Hardcover key is saved (the earlier way). */
  hardcoverKeySaved: boolean;
  /** True when signing in to Hardcover is offered (Armarius is registered there). */
  hardcoverSignIn: boolean;
  hardcoverSignedIn: boolean;
  /** True when the reader's own shelves there can be asked for: a personal key, or a sign-in that allows it. */
  hardcoverShelves: boolean;
  /** The reader's name at Hardcover, when it is known. */
  hardcoverAccount: string | null;
  /** True when Hardcover no longer renews the connection: the reader has to sign in again. */
  hardcoverSignInEnded: boolean;
  hasGoogleBooksKey: boolean;
  /** True when the keys are in the system's secure store; false when they stay in the settings file. */
  keysInVault: boolean;
  watchFrequency: WatchFrequency;
  preferredStore: string | null;
  /** The reader's dictionary asks Wiktionary (docs/READER.md, decision 9): off until the user turns it on. */
  dictionary: boolean;
  /** The mail account books are sent from, or none (docs/MAIL.md, "The contract"). */
  mail: MailAccount | null;
  /** True when its password is saved: the password itself never comes back to the window. */
  hasMailPassword: boolean;
  /** True when the leave given by signing in is saved: it never comes to the window either. */
  hasMailSession: boolean;
  /** The providers this build can sign in at; empty, no sign-in is shown. */
  mailSignIns: MailSignIn[];
  /** The connector for an assistant (docs/CONNECTOR.md): off until the user turns it on. */
  connector: ConnectorSettings;
  /** The library given to the house's other devices (docs/NETWORK.md): off until the user turns it on. */
  served: Served;
  /** True when the password it asks for is saved: it never comes back to the window. */
  hasServedPassword: boolean;
  /** Who is at the window of this computer (`people.ts`); null is the library's first. */
  person?: string | null;
}

/** What an assistant may do, each its own switch. */
export type ConnectorArea = "library" | "firstLines" | "fields" | "organize" | "discover" | "themes" | "layout";

export interface ConnectorSettings {
  on: boolean;
  areas: Record<ConnectorArea, boolean>;
}

/** The connector now: whether it can be reached, who is connected, what was asked today. */
export interface ConnectorState {
  listening: boolean;
  /** Nothing listens because another program of this computer holds the connector's place. */
  taken?: boolean;
  /** The assistants connected, by the name each gives itself (empty when it gives none). */
  hosts: ConnectorHost[];
  /** The day's calls, in the order they came. */
  calls: ConnectorCall[];
}

export interface ConnectorHost {
  name: string;
  version: string;
  /** When it connected (seconds since 1970). */
  since: number;
}

export interface ConnectorCall {
  /** When (seconds since 1970). */
  at: number;
  /** The tool's name ("books_find"). */
  tool: string;
  /** What it was about, as data and not a sentence: the words searched, a book's title, or nothing. */
  summary: string;
  /** How many books were read, or proposed for. */
  books?: number;
  /** The code of the refusal, when the call was refused. */
  error?: string;
}

/** "You might like" (`discover_list`): the books proposed, and how many are still being checked. */
export interface Discovered {
  checking: number;
  suggestions: Suggestion[];
}

/** A book the library does not have, proposed by an assistant, that a source knew. */
export interface Suggestion {
  id: string;
  title: string;
  authors: string[];
  series?: string | null;
  seriesIndex?: number | null;
  language?: string | null;
  /** Its year. */
  published?: string | number | null;
  publisher?: string | null;
  isbn?: string | null;
  /** The assistant's own words: shown as text, marked as its own. */
  reason: string;
  /** The library's books it comes from, by their numbers in the index. */
  because: { id: number; title: string }[];
  /** The assistant, by the name it gives itself (empty when it gives none). */
  by: string;
  /** When it was proposed (seconds since 1970). */
  at: number;
  /** The source that knew the book. */
  source: string;
}

/** What to give an assistant so that it starts Armarius (`connector_host`). */
export interface ConnectorLaunch {
  command: string;
  args: string[];
  /** The assistant's own settings file, when its maker says where it is. */
  file?: string | null;
  /** What is pasted as it is: a line for a terminal, or a piece of that file. */
  text: string;
  /** Whether `connector_bundle` makes a file for it, that it opens instead. */
  bundle?: boolean;
  /** Whether this Armarius runs from a folder that will not be there tomorrow (a Mac's, until the application is moved). */
  fleeting?: boolean;
}

/** Where a mail account can be signed in to, without a password (docs/MAIL.md, "Signing in without a password"). */
export type MailSignIn = "google" | "microsoft";

/** The user's own mail account, as `set_mail_account` keeps it: its server, never its password. */
export interface MailAccount {
  address: string;
  host: string;
  port: number;
  /** "tls": from the first byte (port 465); "starttls": asked for once connected (port 587). */
  security: "tls" | "starttls";
  username: string;
  /** Where it was signed in to; null: by its password. */
  signIn: MailSignIn | null;
}

export interface Offer {
  store: string;
  title: string;
  url: string;
  formattedPrice: string | null;
}

/** What creating Armarius's library in a folder would mean. */
/** What a folder chosen as the library holds. */
export interface LibraryFound {
  target: string;
  kind: "armarius" | "calibre" | "books" | "empty" | "nothing";
  books: number;
  files: number;
  bytes: number;
  /** For "books": the books that will be moved into a folder of their own. */
  toMove: number;
  /** For "calibre": its custom columns, and what each would become (`calibre::columns_left`). */
  columns?: CalibreColumn[];
}

/** A custom column of calibre's: its values stay in calibre's file, brought in or not. */
export interface CalibreColumn {
  label: string;
  name: string;
  /** calibre's kind: text, comments, int, float, bool, datetime, rating, enumeration, composite. */
  kind: string;
  /** How many books have a value in it; none for a column calibre works out (composite). */
  books: number | null;
  /** The kind of field it becomes when it is brought in; none for one that is not taken. */
  as?: FieldKind | null;
  /** The field it became already. */
  field?: string | null;
}

/** What `calibre_columns_bring` did. */
export interface ColumnsBrought {
  /** The library's fields now. */
  fields: Field[];
  /** How many books were given a value, and those books as they are now. */
  books: number;
  changed: Book[];
  /** How many books could not be written. */
  failed: number;
  /** How many values were longer than a field holds, and were cut. */
  cut: number;
  stopped: boolean;
}

/** A folder likely to hold a library, proposed at the first opening (`library_proposed`). */
export interface LibraryProposed {
  target: string;
  kind: "calibre" | "armarius" | "books";
  /** How many books calibre lists in it; none when not counted. */
  books: number | null;
}

/** A folder likely to hold a library, proposed at the first opening (`library_proposed`). */
export interface LibraryProposed {
  target: string;
  kind: "calibre" | "armarius" | "books";
  /** How many books calibre lists in it; none when not counted. */
  books: number | null;
}

export interface AdoptProgress {
  /**
   * The adding's own steps, "read" and "cards" (the books given their card), then the reading of
   * the folder's: "opening", "folders", "index" (the cards read into the index), "writing",
   * "order" (as `ReadingProgress`'s).
   */
  step: "read" | "cards" | "opening" | "folders" | "index" | "writing" | "order";
  done: number;
  total: number;
}

export interface BookProblem {
  book: number;
  /** The book's title, or the file concerned. */
  title: string;
  detail: string;
}

/** What taking a folder as the library did. */
export interface AdoptReport {
  kind: "armarius" | "calibre" | "books" | "empty";
  books: number;
  kept: number;
  moved: number;
  missingFiles: BookProblem[];
  failed: BookProblem[];
  duplicates: BookProblem[];
  /** How many values of calibre's columns were longer than a field holds, and were cut. */
  cut?: number;
  cancelled: boolean;
  seconds: number;
  view: LibraryView | null;
}

export interface AddSkipped {
  file: string;
  /** Title of the book already there (duplicate), or what went wrong. */
  detail: string;
}

/** An original file that is still where it was, though its book is in the library. */
export interface AddLeft {
  file: string;
  /** On an e-reader (which keeps its books), or it could not be taken away. */
  reason: "reader" | "failed";
  /**
   * What the system said, for "failed". For "reader", nothing on an e-reader in use; on a disk of
   * the computer that only may be one, the disk's name.
   */
  detail: string;
}

/** What adding book files to the library did. */
export interface AddReport {
  added: number[];
  duplicates: AddSkipped[];
  failed: AddSkipped[];
  ignored: number;
  /** Original files taken away once their copy was safe in the library. */
  moved: number;
  left: AddLeft[];
  /**
   * The books added, as the window shows them: they join the library shown, which is not sent
   * again (`folder/add.rs`).
   */
  books: Book[];
}

/** File extensions Armarius takes as books (the same list as `bookfile.rs`). */
export const BOOK_EXTENSIONS = ["epub", "pdf", "mobi", "azw", "azw3", "fb2", "cbz", "cbr", "djvu", "lit", "txt", "rtf", "docx", "odt", "kfx"];

export interface BookFile {
  name: string;
  format: string;
  size: number;
  /** Set when Armarius made this file from another of the book's files. */
  converted?: { from: string; engine: string; date: string };
}

/** What sending a book to a reader takes, when it is more than copying a file it has. */
export type ConvertPlan = { book: number; title: string } & (
  | {
      kind: "convert";
      from: string;
      to: string;
      why: "unreadable" | "poor" | "better" | "pages";
      /** What is made instead when the PDF turns out to hold only pictures of pages ("CBZ"). */
      instead?: string;
    }
  | { kind: "impossible"; why: "noSource" | "pagesOnly" | "noTarget" }
);

/** Whether a book's cover can be sharpened on this computer ("Sharpen this cover"). */
export interface EnhanceStatus {
  /** False on a kind of computer the engine does not exist for. */
  supported: boolean;
  /** The engine is already on this computer. */
  installed: boolean;
  /** What downloading the engine weighs. */
  downloadBytes: number;
  /** The cover the book has now. */
  cover: { w: number; h: number } | null;
  /** The cover is worth improving: small, blurry, or on a white page. */
  small: boolean;
  /** It is large in pixels but blurry: it was enlarged before it got here. */
  blurry: boolean;
  /** It is on a white page, or between two bands (the cover is smaller than its picture), which would be left out. */
  margins: boolean;
  /** The engine is needed for it: leaving the white page out is done without. */
  engine: boolean;
}

/** How far a run is: the engine being downloaded (bytes), then at work (0 to 100). */
export type EnhanceProgress = { phase: "download"; done: number; total: number } | { phase: "enhance"; percent: number };

/** A book found, in part or whole, in another (see `overlap.rs`). */
export interface OverlapPart {
  book: Book;
  /** The part of this book's text found in the other, 0 to 1. */
  share: number;
  /** The part of the other book that this one makes up, 0 to 1. */
  ofWhole: number;
  /** The two are the same text (another title, another edition). */
  sameText: boolean;
  /** What of the other is found in this one, by its names in the other's contents, six at most; none when they say nothing. */
  names: string[];
}

export interface OverlapsFound {
  /** Books that hold others. */
  wholes: { book: Book; parts: OverlapPart[] }[];
  compared: number;
  /** Books that could not be compared (no EPUB, or unreadable). */
  skipped: number;
}

/** One of the books taken for the same one ("Duplicates"). */
export interface DuplicateTwin {
  book: Book;
  files: { format: string; size: number }[];
  cover?: { w: number; h: number };
  hasDescription: boolean;
  isbn?: string;
}

/** Books taken for the same one, and the one Armarius would keep. */
export interface DuplicateGroup {
  books: DuplicateTwin[];
  /** sameFile, sameTitleAuthor, sameIsbn, sameText (as the texts were when they were last compared) */
  reasons: string[];
  /** titlesDiffer (one file), textTitlesDiffer (one text in two files), seriesDiffer */
  cautions: string[];
  /** The book proposed to be kept. */
  keep: number;
  /** organized, read, formats, cover, summary */
  keepWhy: string[];
}

/**
 * Where something removed went: the system's recycle bin, or the library's own (`LIBRARY_BIN`),
 * where the disk has none (a network share, a USB stick) or the system's refused it.
 */
export type Gone = "systemBin" | "libraryBin";

/** The library's own bin, a folder inside the library. */
export const LIBRARY_BIN = ".armarius/bin";

/** One thing in the library's bin (`library_bin_list`), the newest first. */
export interface Binned {
  /** Its name in the bin: what `library_bin_put_back` and `library_bin_empty` are given. */
  entry: string;
  /** A book's folder, a shelf, or a file taken away from "My library" (a conflict copy, a file a cut left). */
  kind: "book" | "shelf" | "file";
  /** The book's title, or the shelf's name. */
  name: string;
  /** Where it was in the library. */
  from: string;
  /** When it came to the bin (`YYYY-MM-DDTHH:MM:SSZ`). */
  binned: string;
  /** Why the system's recycle bin did not take it, as the system said. */
  why: string;
  /** Bytes it holds. */
  size: number;
}

/** What `library_bin_put_back` did. */
export interface PutBack {
  kind: "book" | "shelf" | "file";
  /** Where it is now in the library (a book whose folder was taken comes back as "Title (2)"). */
  place: string;
  /** The book put back, as the window shows it. */
  changed: LibraryChanged;
}

/** A cover kept in reserve for a book. */
export interface SpareCover {
  /** Its file, relative to the book's folder. */
  name: string;
  thumb: string;
  w: number;
  h: number;
  version: number;
}

/** The covers a book has of its own: the one in use, and those kept in reserve. */
export interface OwnCovers {
  /** The cover in use: its size and, when Armarius enlarged it, the size it had. */
  cover: { w: number; h: number; enhancedFrom?: { w: number; h: number } } | null;
  spares: SpareCover[];
}

/** A sharpened cover: its size before and after. */
/** Everything Armarius knows about one book. */
export interface BookDetails {
  book: Book;
  /** The summary, as HTML. */
  description: string | null;
  publisher: string | null;
  identifiers: Record<string, string>;
  files: BookFile[];
  /** Field → where its value comes from. */
  sources: Record<string, { code: string; params?: Record<string, unknown> }[]>;
  /** The days it was finished, in order. */
  finished?: string[];
  /** How many changes can be undone. */
  history: number;
  folder: string;
  /** How many highlights, notes and bookmarks it has; not there when the program does not keep any. */
  notes?: number;
}

/** The editable part of a book's card, as the edit form sends it. */
export interface BookEdit {
  title: string;
  authors: string[];
  series: { name: string; index: number | null } | null;
  cycle: { name: string; index: number | null } | null;
  tags: string[];
  languages: string[];
  published: string | null;
  publisher: string | null;
  /** New summary (HTML); null leaves it alone. */
  description: string | null;
  rating: number | null;
  /** The library's own fields that change: null empties one, one not named is left as it is. */
  fields: FieldChanges;
}

/** A family of e-readers: what it opens. */
export interface ReaderProfile {
  id: string;
  /** Empty for "another e-reader or a USB disk". */
  name: string;
  formats: string[];
}

/** An e-reader plugged in by USB. */
export interface ReaderDevice {
  /** Where it is mounted; `mtp:<serial number>` for a reader that speaks MTP. */
  root: string;
  /** "mtp": a reader that is not a disk (recent Kindles, Android readers and phones): nothing to eject. */
  transport: "disk" | "mtp";
  /** A disk of the computer, used as an e-reader on the user's word: nothing to eject. */
  fixed?: boolean;
  /** What tells this disk from another: used to remember the brand the user gave it. */
  key: string;
  name: string;
  /** Its family (a `ReaderProfile` id); "generic" when it was not recognised. */
  profile: string;
  /** "auto": recognised from the disk. "chosen": the user said so. "none": not recognised. */
  recognised: "auto" | "chosen" | "none";
  /** Formats it opens, best first. */
  formats: string[];
  /** Where books go on it, relative to its root. */
  booksFolder: string;
  firmware: string | null;
  freeBytes: number | null;
  totalBytes: number | null;
  /** Books of the library that Armarius sent to it (index ids). */
  onDevice: number[];
}

export interface SendProblem {
  book: number;
  title: string;
  code: string;
  detail: string;
}

export interface SendReport {
  sent: number[];
  bytes: number;
  noFormat: SendProblem[];
  /** Books converted into a format the reader opens before they were sent. */
  converted: number[];
  /** The pages of PDFs drawn as pictures, to make CBZs of them. */
  drawnPages: number;
  failed: SendProblem[];
  cancelled: boolean;
}

export interface ScanReport {
  books: number;
  added: number;
  updated: number;
  removed: number;
  unreadable: string[];
  duplicates: string[];
  /** Copies a sync tool left after a conflict, as paths in the library. */
  conflicts: string[];
  /** Files a cut left half written (`….part`), and books' folders an adding cut before their card (`Author/Title/`). */
  unfinished: string[];
  thumbsMade: number;
  /** Thumbnails left to be made once the library is open. */
  thumbsLeft: number;
  seconds: number;
}

export interface ImportProgress {
  step: "database" | "covers";
  done: number;
  total: number;
}

// ---------------------------------------------------------------- What was read, from elsewhere

/** Whose file it is (`readings::Service`). */
export type ReadingKind = "babelio" | "goodreads" | "storygraph" | "hardcover";

/** A book the file of another service says something new of (`readings::Found`). */
export interface ReadingFound {
  id: number;
  uuid: string;
  title: string;
  authors: string[];
  /** The mark it would be given; null when that is not what is new. */
  status: "reading" | "read" | null;
  /** It would be set aside. */
  aside: boolean;
  /** It would be put on the shelf "To read". */
  toRead: boolean;
  /** The days it was finished that its card does not have (YYYY-MM-DD). */
  finished: string[];
  /** Stars, by halves; null when it has some, or the file none. */
  rating: number | null;
  by: "isbn" | "title" | "original";
  /** Only a part of the title, or the series and the number, is the same when false (or `begun`): not chosen unless the user does. */
  sure: boolean;
  /** Set aside there, and being read here. */
  begun: boolean;
  /** Its titles in the file. */
  from: string[];
}

/** What the file would change (`readings_look`). */
export interface ReadingsLook {
  kind: ReadingKind;
  lines: number;
  found: ReadingFound[];
  same: number;
  missing: { title: string; author: string }[];
  /** What the file has that is not brought: how many reviews, and how many shelves and tags. */
  left: { reviews: number; shelves: number };
  /** The books whose new stars were rounded to the half. */
  rounded: number;
  /** How many ISBNs the BnF can be asked about: of the lines not found, or not surely. */
  askable: number;
  unanswered: boolean;
  stopped: boolean;
}

/** How far a book is, on either side (`readings::Status`). */
export type ReadingMark = "toRead" | "aside" | "reading" | "read";

/** A book Hardcover would be told of (`readings::hardcover::Sent`). */
export interface ReadingSent {
  id: number;
  title: string;
  /** How far it is here; null when that is not what is new. */
  status: ReadingMark | null;
  rating: number | null;
  /** The days it was finished that are not there. */
  finished: string[];
  /** How far it is there; null for a book not on the user's shelves. */
  there: ReadingMark | null;
}

/** What Hardcover would be told (`readings_send_look`). */
export interface ReadingsToSend {
  books: ReadingSent[];
  same: number;
  /** Books with a mark here that Hardcover does not know by their ISBN, or that have none. */
  missing: number;
}

// ---------------------------------------------------------------- What a reading found

/** A file as "My library" shows it. */
export interface Seen {
  /** Its path in the library, with `/`. */
  path: string;
  size: number;
  /** When it last changed, in milliseconds since 1970. */
  modified: number;
}

/** One of the two cards, or files, of a conflict: the one under its own name, or the copy beside it. */
export type Side = "original" | "copy";

/** How a conflict is settled (`library_settle_conflict`). */
export type Keep = Side | "both";

/** A field of a card where the two cards of a conflict differ. */
export interface CardField {
  name: string;
  /** Its value in each card (absent where the card has none). */
  original?: unknown;
  copy?: unknown;
  /** The card that changed it, where it can be told; null where both did, or it cannot be told. */
  changedBy: Side | null;
}

/** A copy a sync tool left beside a file it could not reconcile with another device's. */
export interface Conflict {
  copy: Seen;
  of: "card" | "bookFile" | "cover" | "other";
  original: Seen | null;
  /** The book's folder it is in (`Author/Title`). */
  book: string | null;
  fields: CardField[];
  same: number;
  copyUnreadable: boolean;
  originalUnreadable: boolean;
}

/** A file a cut left half written, or a book's folder an adding cut before its card. */
export interface Unfinished {
  /** A file's path, or a folder's ending with `/`. */
  path: string;
  folder: boolean;
  file: Seen | null;
  becomes: string | null;
  becomesWhat: "card" | "cover" | "bookFile" | "history" | "other" | null;
  /** The file it was to become is there, whole. */
  wholeThere: boolean;
  /** For a folder: what it holds. */
  holds: Seen[];
  /** For a folder: it holds a book's file whole, which can be added as a book. */
  addable: boolean;
}

/** What the last reading of the whole folder found that is no book (`library_found`). */
export interface Found {
  conflicts: Conflict[];
  unfinished: Unfinished[];
  unreadable: string[];
  /** Folders whose card has the id of the book in another (`of`), the one that is shown. */
  copies: { folder: string; of: string }[];
}

/** What settling a conflict, or taking a thing away, did. */
export interface Settled {
  gone: Gone;
  changed: LibraryChanged;
}

/** What adding the book of a folder with no card did (`library_add_left`). */
export interface AddedLeft {
  report: { added: number[]; duplicates: { file: string; detail: string }[]; failed: { file: string; detail: string }[] };
  /** Where the folder went once its book was in; null when the adding failed and it stayed. */
  gone: Gone | null;
}

/** Which of two books a field, or the cover, is taken from when they are made one (`merge::Pick`). */
export type MergeSide = "keep" | "other";

/** A field the two books do not give alike (`merge::Choice`). */
export interface MergeChoice {
  name: string;
  /** Its value in each card; absent where the card has none. */
  keep?: unknown;
  other?: unknown;
  /** The side proposed: the one that has it, the one read, the one changed last. */
  proposed: MergeSide;
}

/** Two books side by side, before they are made one (`books_compare`). */
export interface MergeComparison {
  keep: Book;
  other: Book;
  fields: MergeChoice[];
  /** How many fields both give alike. */
  same: number;
  /** The formats the kept book receives (one it has already comes as a second file). */
  formats: string[];
  /** Both have a cover: which stays is chosen too. */
  covers: boolean;
  coverProposed: MergeSide;
}

/** What the user chose, for one of the books made one with the kept one (`merge::Picks`). */
export interface MergePicks {
  fields: Record<string, MergeSide>;
  cover: MergeSide | null;
}

/** What making books one did (`books_merge`). */
export interface MergeDone {
  book: Book;
  formats: string[];
  /** The numbers of the books that went to the bin. */
  gone: number[];
  /** How many of them went to the library's bin, not the system's. */
  libraryBin: number;
}

/** A file attached to a book (`book_attach`). */
export interface AttachDone {
  book: Book;
  format: string;
  /** It took the place of the book's file of that format, which went to the library's bin. */
  replaced: boolean;
}

/** A folder the renaming moves, or cannot (`names::Move`). */
export interface FolderMove {
  id: number;
  title: string;
  from: string;
  to: string;
}

/** A folder left as it is, and why: tooLong, sameName, inUse (`names::Cannot`). */
export interface FolderLeft extends FolderMove {
  why: "tooLong" | "sameName" | "inUse" | string;
}

/** What renaming every folder would do (`folders_rename_plan`). */
export interface RenamePlan {
  books: number;
  folders: number;
  examples: FolderMove[];
  cannot: FolderLeft[];
  /** The library is calibre's too (its `metadata.db` is there): calibre would no longer find the books moved. */
  calibre: boolean;
}

/** What the renaming did (`folders_rename`). */
export interface RenameDone {
  renamed: number;
  cannot: FolderLeft[];
  stopped: boolean;
}

/** The user's own rules for "To organize", kept with the library (`folder::rules::Rules`). */
export interface OrganizeRules {
  /** A series' name as a source or a book spells it → the name the user keeps. */
  seriesAliases: Record<string, string>;
  tagsProtected: string[];
  /** The sagas whose order the user kept, by name: which order it is and what was read for it.
   * No source renumbers their books. */
  sagas?: Record<string, { numbers: "published" | "story" | "listed"; read: string[] }>;
}

/** A rule an assistant proposed, which waits for the user's word (`rules_waiting`). */
export interface RuleWaiting {
  id: string;
  rule: { kind: "seriesAlias"; from: string; to: string } | { kind: "tagProtected"; tag: string };
  /** Why, in the assistant's own words. */
  reason: string;
}
