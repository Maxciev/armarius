import { Fragment, Suspense, lazy, useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { BOOK_EXTENSIONS, type AttachDone, type Book, type BookDetails, type BookEdit, type BookFile, type Gone, type LibraryView, type OwnCovers } from "../types";
import { CoverTile, CoverViewer, type ViewCover } from "./CoverViewer";
import { CoverSharpen } from "./CoverSharpen";
import { ContextMenu, type Menu, type MenuItem } from "./ContextMenu";
import { cycleOf, errorMessage, fmtBytes, fmtIndex, IMAGE_EXTENSIONS, thumbUrl, year, type ShelfBy } from "../library";
import { readableFormat, readableFormats, type ReadingStart } from "../reading";
import { confirmFirst } from "../dialogs";
import { say, sayFailed } from "../messages";
import { onTurned, sayDone, sayWhat } from "../undo";
import { sayWhereItWent } from "../libraryBin";
import { takeDrops } from "../dropOnto";
import { sayPut, type Shelves } from "../finding";
import { NameForm } from "./Shelves";
import { usePlugged } from "../plugged";
import { ReadButton } from "./ReadButton";
import { useLatest } from "../latest";
import { freeForm, guardForm } from "../leavingForm";
import { offerOpenBook, type OpenBook } from "../openBook";
import { onPhone } from "../phone";
import { useEscape } from "../popover";
import { atPageFoot } from "../pageFoot";
import type { KnownReader } from "../readers";
import { sendItems, sendLabel, sendTargets, targetKey, type SendTarget } from "../sending";
import { PAGE_FORMATS, useConvert } from "../useConvert";
import { useBooksAsked } from "../asking";
import { nextIndex } from "../keys";
import { useLinesOf, type LineSource } from "../lines";
import { StarsChoice } from "./StarsChoice";
import { NameBox } from "./NameBox";
import { COMMAS, type NameKind } from "../completing";
import { TO_READ, rateBook, setAside, setFinished } from "../readingLife";
import { useWindowSetting } from "../windowSettings";
import { draftedChanges, draftsOf, fieldOfCard, fieldText, useFields, type Drafts, type Field, type FieldWords } from "../ownFields";
import type { LibraryEvents } from "../libraryEvents";
import { identifierName } from "../identifiers";
import { coverLabel, LANGUAGE_CODES, languageName, renderMessage, renderSource, safeSummary, seriesText, summaryToText, textToSummary, type CoverSearch } from "../sorting";

// (the boxes of the library's own fields: read ahead with the pages, see `readAhead`)
export const loadFieldInputs = () => import("./FieldInputs");
const FieldInputs = lazy(loadFieldInputs);
// (the days it was finished, and the card that asks its rating)
export const loadFinishedDays = () => import("./FinishedDays");
const FinishedDays = lazy(() => loadFinishedDays().then((m) => ({ default: m.FinishedDays })));
export const loadRatingCard = () => import("./RatingCard");
const RatingCard = lazy(() => loadRatingCard().then((m) => ({ default: m.RatingCard })));
const BookNotes = lazy(() => import("./BookNotes"));

/** A summary longer than this, in letters, is folded: its first lines, and "Read on". */
const SUMMARY_FOLDED_OVER = 700;

/** Where a menu opened by a button opens: under it. */
function under(e: MouseEvent<HTMLElement>): Menu["at"] {
  const box = e.currentTarget.getBoundingClientRect();
  return { x: box.left, y: box.bottom };
}

/** Card field → the label it has elsewhere in the interface. */
const FIELD_LABELS: Record<string, string> = {
  title: "sort.fields.title",
  authors: "sort.fields.authors",
  series: "sort.fields.series",
  cycle: "sort.fields.cycle",
  published: "sort.fields.pubdate",
  description: "sort.fields.comments",
  tags: "sort.fields.tags",
  languages: "sort.fields.languages",
  identifiers: "book.identifiers",
  cover: "sort.cover",
  publisher: "book.publisher",
  rating: "book.rating",
};

interface Props {
  lib: LibraryView;
  id: number;
  /** The book is read and its page drawn, not shown yet (`coming.ts`). */
  onDrawn?: () => void;
  onBack: () => void;
  /** Opens a series, on one of its cycles when one is given. */
  onOpenSeries: (name: string, cycle?: string) => void;
  /** Opens the books of an author, or of a cycle that belongs to no series. */
  onOpenShelf: (by: ShelfBy, name: string) => void;
  /** The book changed: its card as it is now (the library shows it, and its cover again). */
  onChanged: (book: Book) => void;
  /** The details typed by hand were saved: the page closes, back where the user came from. */
  onSaved: (title: string) => void;
  onRemoved: (title: string) => void;
  /** Asks the sources about this book ("To sort"). */
  onSort: (book: Book) => void;
  /** Opens the book in Armarius's reader; in `at.format` when one of several was chosen here. */
  onRead: (book: Book, at?: ReadingStart) => void;
  /** The part already read here, 0 to 1, when the book was begun. */
  readAt?: number;
  /** The format it was left in, or the one chosen since: the one "Read" opens, if the book still has it. */
  readIn?: string;
  /** The library's shelves, where it keeps some: the book is put on them from here. */
  shelves?: Shelves;
  /** Opens a tag's page: the Library, filtered on it. */
  onOpenTag?: (name: string) => void;
  /** Opens the page of another book (a volume of the same series). */
  onOpenBook?: (id: number) => void;
  /** The e-readers the library knows: those that have an address are sent to by mail. */
  readers?: readonly KnownReader[];
  /** Sends the book to an e-reader plugged in, or by mail (`format`: the one file chosen by hand). */
  onSend?: (to: SendTarget, format?: string) => void;
  /** Where the lines of the other volumes of the series come from, and what tells when they change. */
  lines?: LineSource;
  events?: LibraryEvents;
  /** The book, or another, is being read over the page. */
  covered?: boolean;
}

interface Form {
  title: string;
  authors: string;
  series: string;
  seriesIndex: string;
  cycle: string;
  cycleIndex: string;
  tags: string;
  language: string;
  published: string;
  publisher: string;
  rating: number;
  summary: string;
  /** What is typed in the library's own fields. */
  own: Drafts;
}

function toForm(d: BookDetails, fields: readonly Field[]): Form {
  const b = d.book;
  const cycle = cycleOf(b);
  const date = b.pubdate?.slice(0, 10) ?? "";
  return {
    title: b.title,
    authors: b.authors.join("\n"),
    series: b.series ?? "",
    seriesIndex: b.series && b.seriesIndex !== null ? String(b.seriesIndex) : "",
    cycle: cycle?.value ?? "",
    cycleIndex: cycle?.index != null ? String(cycle.index) : "",
    tags: b.tags.join(", "),
    language: b.languages[0] ?? "",
    // a date known to the year or the month is shown that way
    published: date.endsWith("-01-01") ? date.slice(0, 4) : date.endsWith("-01") ? date.slice(0, 7) : date,
    publisher: d.publisher ?? "",
    rating: (b.rating ?? 0) / 2,
    summary: d.description ? summaryToText(d.description) : "",
    own: draftsOf(fields, b.fields),
  };
}

/** Whether something was typed in the form: what it holds is no longer what the book holds. */
function typedIn(form: Form, d: BookDetails, fields: readonly Field[]): boolean {
  const { own, ...rest } = toForm(d, fields);
  return (Object.keys(rest) as (keyof typeof rest)[]).some((key) => form[key] !== rest[key]) || fields.some(({ id }) => (form.own[id] ?? "") !== (own[id] ?? ""));
}

/** Whether a first publication is one the card takes, as `tidy_date` (`folder/edit.rs`) reads it: a year, a month, a day. */
function isPublished(text: string): boolean {
  const [, year, month, day] = /^(\d{4})(?:-(\d{2})(?:-(\d{2}))?)?$/.exec(text.trim()) ?? [];
  const within = (part: string | undefined, most: number) => part === undefined || (Number(part) >= 1 && Number(part) <= most);
  return !!year && within(year, 2999) && within(month, 12) && within(day, 31);
}

/** The boxes that can keep the form from being saved, in its order. */
const CHECKED = ["title", "seriesIndex", "cycleIndex", "published"] as const;
type Checked = (typeof CHECKED)[number];

/** Those that do keep it from being saved, each with what is wrong (a key of the translations). */
function wrongIn(form: Form, d: BookDetails, fields: readonly Field[]): Partial<Record<Checked, string>> {
  const date = form.published.trim();
  const noNumber = (text: string) => text.trim() !== "" && number(text) === null;
  return {
    ...(form.title.trim() ? {} : { title: "book.formTitleMissing" }),
    ...(noNumber(form.seriesIndex) ? { seriesIndex: "fields.badNumber" } : {}),
    ...(noNumber(form.cycleIndex) ? { cycleIndex: "fields.badNumber" } : {}),
    // (a date left as the card holds it is sent back as it is)
    ...(!date || date === toForm(d, fields).published || isPublished(date) ? {} : { published: "fields.badDate" }),
  };
}

/** No reader known. */
const NO_READERS: readonly KnownReader[] = [];

/** No file: what a page not read yet converts. */
const NO_FILES: readonly BookFile[] = [];

function number(text: string): number | null {
  const n = Number(text.trim().replace(",", "."));
  return text.trim() && Number.isFinite(n) ? n : null;
}

function toEdit(form: Form, d: BookDetails, fields: readonly Field[]): BookEdit {
  const initial = toForm(d, fields);
  const lines = (text: string, separator: RegExp) =>
    text
      .split(separator)
      .map((x) => x.trim())
      .filter(Boolean);
  // the other languages of a book in several languages are kept
  const languages = form.language ? [form.language, ...d.book.languages.filter((l) => l !== form.language && l !== d.book.languages[0])] : [];
  return {
    title: form.title,
    authors: lines(form.authors, /\n/),
    // (a number left empty: in the series, without a number)
    series: form.series.trim() ? { name: form.series, index: number(form.seriesIndex) } : null,
    cycle: form.cycle.trim() ? { name: form.cycle, index: number(form.cycleIndex) } : null,
    // commas of every script: Latin, Chinese and Japanese, Arabic
    tags: lines(form.tags, COMMAS),
    languages,
    // a date left as it was is sent back as the card holds it (it may know the exact day)
    published: form.published.trim() === initial.published ? (d.book.pubdate?.slice(0, 10) ?? null) : form.published.trim() || null,
    publisher: form.publisher.trim() || null,
    // the summary is sent only when it was edited: the card may hold richer formatting
    description: form.summary.trim() === initial.summary.trim() ? null : textToSummary(form.summary),
    rating: form.rating || null,
    // (only those changed: a field left as it was is not written again)
    fields: draftedChanges(fields, d.book.fields, form.own),
  };
}

/** Gives the palette what the page offers (`openBook.ts`); draws nothing. */
function Offered({ title, items }: OpenBook) {
  useEffect(() => offerOpenBook({ title, items }));
  useEffect(() => () => offerOpenBook(null), []);
  return null;
}

export function BookPage({
  lib,
  id,
  onDrawn,
  onBack,
  onOpenSeries,
  onOpenShelf,
  onChanged,
  onSaved,
  onRemoved,
  onSort,
  onRead,
  readAt,
  readIn,
  shelves,
  onOpenTag,
  onOpenBook,
  readers = NO_READERS,
  onSend,
  lines,
  events,
  covered = false,
}: Props) {
  const { t, i18n } = useTranslation();
  const fields = useFields();
  const [details, setDetails] = useState<BookDetails | null>(null);
  const [cover, setCover] = useState<string | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const formId = useId();
  // the boxes whose fault is said: those left, and all of them once "Save" was pressed (a word
  // half typed is no fault yet)
  const [left, setLeft] = useState<Partial<Record<Checked, boolean>>>({});
  const [working, setBusy] = useState(false);
  // (while the folder is being taken in, what would write in it waits: session N3 of the audit)
  const busy = working || !!lib.takingIn;
  const [error, setError] = useState<unknown>(null);
  // "Change the cover": what the sources hold, and the one picked
  const [covers, setCovers] = useState<{ searching: boolean; source: string; found: CoverSearch | null; chosen: string | null } | null>(null);
  const coverRun = useRef(0);
  // the cover changed (another one chosen, one of the reserve put in use): "Sharper cover" asks again what it can do
  const [coverStamp, setCoverStamp] = useState(0);
  // files are being dropped on the page: they will be attached to the book
  const page = useRef<HTMLDivElement>(null);
  const [dropOn, setDropOn] = useState(false);

  /** Reads the book again; its details, or null when they cannot be read. */
  const load = useCallback(async (): Promise<BookDetails | null> => {
    try {
      const found = await invoke<BookDetails>("book_details", { id });
      setDetails(found);
      return found;
    } catch (e) {
      setError(e);
      return null;
    }
  }, [id]);
  const drawn = details !== null;
  useLayoutEffect(() => {
    if (drawn) onDrawn?.();
  }, [drawn, onDrawn]);
  // a gesture taken back by Ctrl+Z (or done again) that changed this book: shown as it is now
  useEffect(() => onTurned((ids) => void (ids.includes(id) && load())), [id, load]);
  /** Reads the book again and tells the library, which changes this book alone. */
  const reload = useCallback(async () => {
    const found = await load();
    if (found) onChanged(found.book);
  }, [load, onChanged]);

  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- another book: what was shown of the one before goes before it is read
    setDetails(null);
    setForm(null);
    setError(null);
    coverRun.current += 1;
    setCovers(null);
    load();
  }, [load]);

  /**
   * Attaches files to the book as new formats (`book_attach`), each one gesture said with "Undo".
   * A format the book has already is replaced only once the user agreed: the earlier file goes to
   * the library's bin.
   */
  const attach = useCallback(
    async (paths: string[]) => {
      const title = details?.book.title ?? "";
      setBusy(true);
      setError(null);
      try {
        for (const path of paths) {
          let done: AttachDone;
          try {
            done = await invoke<AttachDone>("book_attach", { id, path, replace: false });
          } catch (e) {
            if (!(e && typeof e === "object" && "code" in e && e.code === "formatThere")) throw e;
            const format = (path.split(".").pop() ?? "").toUpperCase();
            if (!(await confirmFirst(t("attach.replace", { format, title })))) continue;
            done = await invoke<AttachDone>("book_attach", { id, path, replace: true });
          }
          onChanged(done.book);
          await sayDone(t(done.replaced ? "attach.replaced" : "attach.done", { format: done.format, title }), { about: title });
        }
      } catch (e) {
        // said at the bottom of the window, where it is seen however far the page is scrolled (a
        // picture dropped on the page is refused there: it is not a book's file)
        sayFailed(t("said.fileNotAttached"), e, { about: title });
      } finally {
        await load();
        setBusy(false);
      }
    },
    [details?.book.title, id, load, onChanged, t],
  );
  // a file dropped on the page is attached to the book (`dropOnto.ts`; elsewhere, the book being
  // read over the page included, the window adds it to the library)
  const attachLatest = useRef(attach);
  useEffect(() => {
    attachLatest.current = attach;
  }, [attach]);
  useEffect(() => takeDrops({ at: () => page.current, over: setDropOn, take: (paths) => void attachLatest.current(paths) }), []);

  // The form opened: the keyboard on its title; put away: on the button that opened it. (On a
  // phone the box would bring the keyboard drawn on the screen over the form.)
  const editing = form !== null;
  const wasEditing = useRef(false);
  useEffect(() => {
    if (editing === wasEditing.current) return;
    wasEditing.current = editing;
    if (!editing) page.current?.querySelector<HTMLElement>(".book-edit")?.focus();
    else if (!onPhone()) page.current?.querySelector<HTMLElement>(".book-form input")?.focus();
  }, [editing]);
  /** Whether the form may go: true at once when nothing was typed in it, else what is answered. */
  const mayLeave = (): true | Promise<boolean> =>
    form && details && typedIn(form, details, fields) ? confirmFirst(t("book.formLeave"), { yes: t("book.formLeaveYes"), no: t("book.formLeaveNo"), danger: true }) : true;
  /** Puts the form away, or asks first when something was typed in it; false when it stays. */
  const leaveForm = async (): Promise<boolean> => {
    if (!(await mayLeave())) return false;
    setForm(null);
    freeForm();
    return true;
  };
  // (another page asked for, by the menu or the search: the same question; not of a form being saved)
  const mayLeaveNow = useLatest(mayLeave);
  const guarded = editing && !working;
  useEffect(() => (guarded ? guardForm(() => mayLeaveNow.current()) : undefined), [guarded, mayLeaveNow]);
  // (not of a form under the book being read, nor while it is being saved)
  useEscape(editing && !working, () => {
    if (!page.current?.closest("[inert]")) void leaveForm();
  });

  // the book's own covers: the one in use, with its size, and those kept in reserve
  const [own, setOwn] = useState<OwnCovers | null>(null);
  // the cover looked at in large, when one is
  const [viewing, setViewing] = useState<string | null>(null);
  const loadSpares = useCallback(() => {
    invoke<OwnCovers>("book_own_covers", { id })
      .then(setOwn)
      // (the covers kept in reserve are only offered: without them the page has its cover and its search)
      .catch(() => setOwn(null));
  }, [id]);
  // (the page is drawn anew for each book, see `Layers.tsx`: no cover of another one is left here)
  useEffect(loadSpares, [loadSpares]);
  // a cover deleted, then brought back by Ctrl+Z: the reserve is read again, and what can be done
  // for the cover is asked again
  useEffect(
    () =>
      onTurned((ids) => {
        if (!ids.includes(id)) return;
        loadSpares();
        setCoverStamp((n) => n + 1);
      }),
    [id, loadSpares],
  );
  const spares = own?.spares ?? [];

  // the covers found open in sight of "Change the cover…", the page brought there, the focus with them
  const coversPanel = useRef<HTMLElement>(null);
  const coversOpen = covers !== null;
  useEffect(() => {
    if (!coversOpen) return;
    const panel = coversPanel.current;
    panel?.scrollIntoView?.({ block: "nearest" });
    panel?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }, [coversOpen]);

  // a search still running when the page is left is stopped
  useEffect(
    () => () => {
      coverRun.current += 1;
      invoke("cancel_book_cover_search").catch((e) => sayFailed(i18n.t("said.coverSearchNotStopped"), e));
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps -- when the page is left, in the language of that moment
    [],
  );

  // The cover at full size, fetched as a file and shown from memory.
  const stamp = details ? `${details.book.id}-${details.history}-${details.book.hasCover}` : "";
  if (!details?.book.hasCover && cover) setCover(null);
  useEffect(() => {
    if (!details?.book.hasCover) return;
    let url: string | null = null;
    let cancelled = false;
    invoke<ArrayBuffer>("book_cover", { id })
      .then((bytes) => {
        if (cancelled) return;
        url = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
        setCover(url);
      })
      .catch((e) => {
        if (cancelled) return;
        setCover(null);
        sayFailed(t("said.coverNotRead"), e, { about: details.book.title });
      });
    return () => {
      cancelled = true;
      if (url) URL.revokeObjectURL(url);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the stamp names the book, its version and its cover: fetched again when one changes
  }, [stamp]);

  // the menu "⋯" of the book, or of one of its files, when one is open
  const [menu, setMenu] = useState<Menu | null>(null);
  // a shelf being named, from "New shelf…" of the menu
  const [naming, setNaming] = useState(false);
  // the book was marked as read here: its rating asked, and the day
  const askRating = useWindowSetting("askRating");
  const [asking, setAsking] = useState(false);
  // a long summary, unfolded
  const [wholeSummary, setWholeSummary] = useState(false);
  // (looked for while the page is shown: plugging a reader in is enough for "Send to")
  const targets = sendTargets(usePlugged(true), readers);
  const convert = useConvert(id, details?.book.title ?? "", details?.files ?? NO_FILES, () => void reload());

  /** What failed: on the page; among the messages while a book is read over it (asked from the palette), its banner not being seen. */
  const failed = (e: unknown) => {
    if (covered) sayFailed(errorMessage(e), undefined, { about: details?.book.title });
    else setError(e);
  };

  /** Runs a change, then shows the book as it is now. */
  const change = async (action: () => Promise<unknown>, done: string | null, gesture = true) => {
    setBusy(true);
    setError(null);
    try {
      await action();
      await reload();
      loadSpares();
      setCoverStamp((n) => n + 1);
      // (a gesture of the journal is said with "Undo"; the book's own undo is not one)
      if (done && gesture) await sayDone(done, { about: details?.book.title });
      else if (done) say(done, { about: details?.book.title });
      return true;
    } catch (e) {
      failed(e);
      return false;
    } finally {
      setBusy(false);
    }
  };

  if (!details) {
    return (
      <>
        <button type="button" className="link small" onClick={onBack}>
          {t("book.back")}
        </button>
        {error ? (
          <p className="banner banner-error" role="alert">
            {errorMessage(error)}
          </p>
        ) : null}
      </>
    );
  }

  const b: Book = details.book;
  const cycle = cycleOf(b);
  const nf = new Intl.NumberFormat(i18n.language);
  // ("EPUB · 1.2 MB", a menu’s title: read from the right where the page is)
  const rtl = i18n.dir() === "rtl" ? "\u200f" : "";
  const stars = (b.rating ?? 0) / 2;

  /** "Edit": the form, as the card is now. */
  const startForm = () => {
    setLeft({});
    setForm(toForm(details, fields));
  };
  const wrong = form ? wrongIn(form, details, fields) : {};
  const save = async () => {
    if (!form) return;
    // (what is wrong is said beside its box, where the keyboard goes)
    const first = CHECKED.find((key) => wrong[key]);
    if (first) {
      setLeft(Object.fromEntries(CHECKED.map((key) => [key, true])));
      document.getElementById(`${formId}-${first}`)?.focus();
      return;
    }
    if (await change(() => invoke("book_update", { id, edit: toEdit(form, details, fields) }), t("book.saved"))) {
      setForm(null);
      freeForm();
      onSaved(form.title.trim());
    }
  };

  const pickFiles = async () => {
    const picked = await open({ multiple: true, title: t("attach.dialog"), filters: [{ name: t("add.fileType"), extensions: BOOK_EXTENSIONS }] });
    const paths = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (paths.length) await attach(paths);
  };

  const pickCover = async () => {
    const picked = await open({ multiple: false, title: t("book.coverDialog"), filters: [{ name: t("book.imageType"), extensions: IMAGE_EXTENSIONS }] });
    if (typeof picked !== "string") return;
    if (await change(() => invoke("book_set_cover", { id, path: picked }), t("book.saved"))) closeCovers();
  };

  const closeCovers = () => {
    coverRun.current += 1;
    if (covers?.searching) invoke("cancel_book_cover_search").catch((e) => sayFailed(t("said.coverSearchNotStopped"), e));
    setCovers(null);
    setCoverStamp((n) => n + 1);
  };

  /** Asks the sources for covers of this book; the panel shows them as they are known. */
  const searchCovers = async () => {
    const run = ++coverRun.current;
    setError(null);
    setCovers({ searching: true, source: "", found: null, chosen: null });
    const unlisten = await listen<string>("book-cover-search", (e) => {
      if (coverRun.current === run) setCovers((c) => (c ? { ...c, source: e.payload } : c));
    });
    try {
      const found = await invoke<CoverSearch>("book_cover_search", { id });
      if (coverRun.current === run) setCovers({ searching: false, source: "", found, chosen: found.recommended ?? found.covers[0]?.key ?? null });
    } catch (e) {
      if (coverRun.current === run) {
        setCovers((c) => (c ? { ...c, searching: false } : c));
        setError(e);
      }
    } finally {
      unlisten();
    }
  };

  const useCover = async () => {
    const cover = covers?.found?.covers.find((c) => c.key === covers.chosen);
    if (!cover) return;
    if (await change(() => invoke("book_cover_from_web", { id, cover }), t("book.saved"))) setCovers(null);
  };

  /** Keeps the cover chosen in the search next to the book, without changing the book's cover. */
  const reserveCover = async () => {
    const cover = covers?.found?.covers.find((c) => c.key === covers.chosen);
    if (!cover) return;
    setBusy(true);
    setError(null);
    try {
      await invoke("book_cover_reserve", { id, cover });
      loadSpares();
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };

  /** A cover of the reserve becomes the book's cover; the one it replaces goes into the reserve. */
  const takeSpare = async (name: string) => {
    if (await change(() => invoke("book_use_spare", { id, name }), t("book.saved"))) loadSpares();
  };

  /**
   * Deletes the book's cover (`spare` null) or one of its reserve: it goes to the bin, said with
   * "Undo". A book left without a cover takes none from its reserve unless asked.
   */
  const deleteCover = async (spare: string | null) => {
    setViewing(null);
    await change(() => invoke("book_delete_cover", { id, spare }), sayWhat({ kind: "coverDeleted", count: 1, name: b.title }));
  };

  const remove = async () => {
    if (!(await confirmFirst(t("book.removeConfirm", { title: b.title }), { yes: t("settings.remove"), no: t("book.cancel"), danger: true }))) return;
    setBusy(true);
    setError(null);
    try {
      const gone = await invoke<Gone>("book_remove", { id });
      onRemoved(b.title);
      sayWhereItWent(gone, { book: b.title });
    } catch (e) {
      setError(e);
      setBusy(false);
    }
  };

  /** The rating set with a click on its stars; the star already set takes it away. */
  const rate = (n: number) => void change(() => rateBook(id, n === Math.round(stars) ? null : n), sayWhat({ kind: "rated", count: 1, name: b.title }));

  // (no day is written: a book marked by hand was often finished long ago. The card asks which)
  const setRead = async () => {
    const read = b.read !== "read";
    setAsking(false);
    const done = await change(() => invoke("book_set_read", { id, read, on: null }), sayWhat({ kind: read ? "read" : "unread", count: 1, name: b.title }));
    setAsking(done && read && askRating);
  };

  // the files the reader shows, and the one "Read" opens: left in, chosen since, or the most comfortable
  const readable = readableFormats(b);
  const readNow = readableFormat(b, readIn);

  /** The book's menu "⋯": what is done less often than reading it. */
  const bookMenu = (): MenuItem[] => {
    const items: MenuItem[] = [];
    if (shelves) {
      const on = !!shelves.list.find((s) => s.id === TO_READ)?.books.includes(id);
      items.push({
        key: "toRead",
        label: t(on ? "readingLife.readNextOff" : "readingLife.readNext"),
        onSelect: () =>
          void shelves.put(TO_READ, [id], !on).then((done) => {
            if (done) sayPut(done, [id], !on);
          }),
      });
    }
    if (b.read !== "read") {
      const aside = b.read !== "aside";
      items.push({
        key: "aside",
        label: t(aside ? "readingLife.setAside" : "readingLife.resume"),
        disabled: busy,
        onSelect: () => void change(() => setAside(id, aside), sayWhat({ kind: aside ? "aside" : "notAside", count: 1, name: b.title })),
      });
    }
    items.push({ key: "organize", label: t("collect.thisBook"), disabled: busy, separated: items.length > 0, onSelect: () => onSort(b) });
    if (shelves) {
      const manual = shelves.list.filter((s) => !s.search && s.id !== TO_READ);
      manual.forEach((shelf, i) => {
        const on = shelf.books.includes(id);
        items.push({
          key: `shelf-${shelf.id}`,
          label: shelf.name,
          checked: on,
          separated: i === 0,
          onSelect: () =>
            void shelves.put(shelf.id, [id], !on).then((done) => {
              if (done) sayPut(done, [id], !on);
            }),
        });
      });
      items.push({ key: "newShelf", label: t("shelves.new"), separated: manual.length === 0, onSelect: () => setNaming(true) });
    }
    if (!onPhone()) items.push({ key: "folder", label: t("book.openFolder"), separated: true, onSelect: () => void revealItemInDir(details.folder).catch(failed) });
    if (details.history > 0) items.push({ key: "undo", label: t("book.undo"), disabled: busy, onSelect: () => void change(() => invoke("book_undo", { id }), t("book.undone"), false) });
    items.push({ key: "remove", label: t("book.remove"), danger: true, separated: true, disabled: busy, onSelect: () => void remove() });
    return items;
  };

  /** One conversion of the book's files, as a menu offers it. */
  const convertItem = ([from, to]: [string, string]): MenuItem => ({
    key: `convert-${to}`,
    label: t("book.convertTo", { format: to }),
    disabled: busy || convert.running,
    // (pages rebuilt into text are to be checked; those of a CBZ look the same, and lose their
    // text; a CBR's pictures are copied as they are)
    note: convert.running
      ? t("work.seeBelow")
      : from === "CBR"
        ? t("convert.cbrNote")
        : to === "CBZ"
          ? (convert.pictures ? `${t("convert.cbzInstead")} ` : "") + t("convert.cbzWarning")
          : PAGE_FORMATS.includes(from)
            ? t("convert.pagesWarning", { format: from })
            : undefined,
    onSelect: () => void convert.run(from, to),
  });

  /** What the palette offers for this book: the page's own buttons and menus, by their names (the shelves have their menu). */
  const offered = (): MenuItem[] => {
    if (editing || covers) return [];
    const less = bookMenu().filter((item) => item.key !== "newShelf" && !item.key.startsWith("shelf-"));
    return [
      { key: "read", label: t("reading.read"), disabled: !readNow, onSelect: () => onRead(b) },
      { key: "edit", label: t("book.edit"), disabled: busy, onSelect: startForm },
      { key: "markRead", label: b.read === "read" ? t("book.markUnread") : t("book.markRead"), disabled: busy, onSelect: () => void setRead() },
      ...less.filter((item) => item.key !== "remove"),
      ...convert.offers.map(([from, to]) => {
        const item = convertItem([from, to]);
        // (the same format made from two of its files: which one is said)
        const twice = convert.offers.filter(([, other]) => other === to).length > 1;
        return { ...item, key: `convert-${from}-${to}`, label: twice ? `${item.label} (${t("convert.from", { format: from })})` : item.label };
      }),
      ...(onSend ? targets.map((to) => ({ key: `send-${targetKey(to)}`, label: sendLabel(to), onSelect: () => onSend(to) })) : []),
      ...less.filter((item) => item.key === "remove"),
    ];
  };

  /** A file's menu: where it lies, what it can be converted into, the readers it can be sent to by mail. */
  const fileMenu = (f: BookFile): MenuItem[] => {
    const sep = details.folder.includes("\\") ? "\\" : "/";
    const items: MenuItem[] = onPhone() ? [] : [{ key: "show", label: t("book.showFile"), onSelect: () => void revealItemInDir(`${details.folder}${sep}${f.name}`).catch(setError) }];
    convert.offers.filter(([from]) => from === f.format).forEach((offer, i) => items.push({ ...convertItem(offer), separated: i === 0 && !onPhone() }));
    // (this file and no other: to each reader that takes its format by mail, plugged in or not)
    if (onSend)
      readers
        .filter((reader) => reader.address && reader.mailFormats?.includes(f.format))
        .forEach((reader, i) => {
          const to: SendTarget = { by: "mail", reader };
          items.push({ key: `mail-${reader.key}`, label: sendLabel(to), separated: i === 0, onSelect: () => onSend(to, f.format) });
        });
    return items;
  };

  /** One box of the form; with `names`, it completes itself with those the library knows. */
  const field = (key: Exclude<keyof Form, "own">, label: string, { hint, wide, names, separator }: { hint?: string; wide?: boolean; names?: NameKind; separator?: RegExp } = {}) => {
    const value = String(form?.[key] ?? "");
    const type = (text: string) => setForm((f) => (f ? { ...f, [key]: text } : f));
    const id = `${formId}-${key}`;
    const checked = CHECKED.find((one) => one === key);
    const said = checked && left[checked] ? wrong[checked] : undefined;
    const own = {
      id,
      type: "text",
      dir: "auto",
      "aria-invalid": said ? true : undefined,
      "aria-describedby": [said ? `${id}-wrong` : "", hint ? `${id}-hint` : ""].filter(Boolean).join(" ") || undefined,
      onBlur: checked ? () => setLeft((now) => (now[checked] ? now : { ...now, [checked]: true })) : undefined,
    } as const;
    return (
      <div className={wide ? "book-field book-field-wide" : "book-field"}>
        <label htmlFor={id}>{label}</label>
        {names ? (
          <NameBox kind={names} label={label} separator={separator} value={value} onText={type}>
            {(box, onText) => <input {...own} {...box} onChange={(e) => onText(e.currentTarget.value)} />}
          </NameBox>
        ) : (
          <input {...own} value={value} onChange={(e) => type(e.currentTarget.value)} />
        )}
        {said ? (
          <span className="own-error small" id={`${id}-wrong`} role="alert">
            {t(said)}
          </span>
        ) : null}
        {hint ? (
          <span className="muted small" id={`${id}-hint`}>
            {hint}
          </span>
        ) : null}
      </div>
    );
  };

  const labelOf = (name: string) => (FIELD_LABELS[name] ? t(FIELD_LABELS[name]) : fieldOfCard(name, fields)?.name);
  const sources = Object.entries(details.sources).filter(([name]) => labelOf(name));
  // the library's own fields this book has something in
  const words: FieldWords = { yes: t("readerBooks.yes"), no: t("readerBooks.no"), language: i18n.language };
  const ownLines = fields.map((f) => ({ field: f, said: fieldText(f, b.fields?.[f.id], words) })).filter((line) => line.said);
  const added = b.added ? new Date(b.added.replace(" ", "T")) : null;
  const addedOn = added && !Number.isNaN(added.getTime()) ? new Intl.DateTimeFormat(i18n.language, { dateStyle: "long" }).format(added) : "";
  const shownCover = cover ?? thumbUrl(lib, b);
  const coverSize = (s: { w: number; h: number }) => `${nf.format(s.w)} × ${nf.format(s.h)}`;
  const spareThumb = (s: OwnCovers["spares"][number]) => `${convertFileSrc(s.thumb)}?v=${s.version}`;
  // every cover of this book that can be looked at in large: its own, then those found online
  const viewCovers: ViewCover[] = [
    ...(shownCover ? [{ key: "current", label: t("sort.coverCurrent"), w: own?.cover?.w, h: own?.cover?.h, thumb: shownCover, full: shownCover }] : []),
    ...spares.map((s) => ({ key: `spare:${s.name}`, label: t("cover.inReserve"), w: s.w, h: s.h, thumb: spareThumb(s), full: () => invoke<ArrayBuffer>("book_spare_cover", { id, name: s.name }) })),
    ...(covers?.found?.covers ?? []).map((c) => ({ key: c.key, label: coverLabel(t, c), w: c.w, h: c.h, thumb: c.thumb, full: c.full, choosable: true })),
  ];
  // the line under the title, as a title page has it: the year, the publisher, the language
  const edition = [year(b), details.publisher ?? "", b.languages.map(languageName).join(", ")].filter(Boolean);
  const identifiers = Object.entries(details.identifiers);
  const longSummary = !!details.description && summaryToText(details.description).length > SUMMARY_FOLDED_OVER;

  return (
    <>
      <button type="button" className="link small" onClick={() => void leaveForm().then((gone) => gone && onBack())}>
        {t("book.back")}
      </button>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}

      <Offered title={b.title} items={offered()} />
      <div className="book-page" ref={page} data-dropping={dropOn || undefined}>
        <aside className="book-side">
          {shownCover ? (
            <button type="button" className="cover-zoom" onClick={() => setViewing("current")} aria-label={t("cover.view")} title={t("cover.view")}>
              <img className="book-big-cover" src={shownCover} alt="" />
            </button>
          ) : (
            // a book without a cover: a plain one, its title on it, as a cloth binding
            <div className="book-big-cover book-nocover book-plain-cover" aria-hidden="true">
              <span className="book-plain-title" dir="auto">
                {b.title}
              </span>
              {b.authors[0] ? (
                <span className="book-plain-author" dir="auto">
                  {b.authors[0]}
                </span>
              ) : null}
            </div>
          )}
          <button type="button" className="secondary book-change-cover" onClick={searchCovers} disabled={busy || !!covers || editing} aria-controls={covers ? "t-covers-panel" : undefined}>
            {t("book.changeCover")}
          </button>
          {viewing !== null && viewCovers.length ? (
            <CoverViewer
              covers={viewCovers}
              start={viewing}
              chosen={covers?.chosen}
              onChoose={covers ? (key) => setCovers((c) => (c ? { ...c, chosen: key } : c)) : undefined}
              onClose={() => setViewing(null)}
            />
          ) : null}
          <div className="book-do">
            <div className="book-read">
              <ReadButton
                percent={readAt && readAt > 0 && readAt < 1 ? new Intl.NumberFormat(i18n.language, { style: "percent" }).format(readAt) : null}
                disabled={editing || !readableFormat(b)}
                onRead={() => onRead(b)}
              />
              <button
                type="button"
                className="chip book-more"
                aria-haspopup="menu"
                aria-label={t("selection.more")}
                title={t("selection.more")}
                disabled={editing}
                onClick={(e) => setMenu({ at: under(e), title: b.title, items: bookMenu() })}
              >
                <span aria-hidden="true">⋯</span>
              </button>
            </div>
            {readableFormat(b) ? null : <p className="muted small">{t("reading.cannot", { formats: b.formats.join(", ") || "—" })}</p>}
            {readable.length > 1 ? (
              // (several files the reader shows: "Read" opens the one named here, which is changed
              // here; on its own line, so that "Continue (41 %)" keeps the width of its button)
              <button
                type="button"
                className="secondary book-read-in"
                aria-haspopup="menu"
                disabled={editing}
                onClick={(e) =>
                  setMenu({
                    at: under(e),
                    title: t("reading.fileToRead"),
                    items: readable.map((format) => ({ key: `read-${format}`, label: t("reading.readFile", { format }), checked: format === readNow, onSelect: () => onRead(b, { format }) })),
                  })
                }
              >
                {t("reading.fileToReadNow", { format: readNow })}
                <span aria-hidden="true">▾</span>
              </button>
            ) : null}
            {details.notes === undefined ? null : (
              <Suspense fallback={null}>
                <BookNotes book={id} count={details.notes} onOpen={readNow ? () => onRead(b, { notes: true }) : undefined} disabled={editing} onChanged={() => void load()} />
              </Suspense>
            )}
            <button type="button" className="secondary" onClick={setRead} disabled={busy || editing}>
              {b.read === "read" ? t("book.markUnread") : t("book.markRead")}
            </button>
            {targets.length && onSend ? (
              <button
                type="button"
                className="secondary"
                aria-haspopup={targets.length > 1 ? "menu" : undefined}
                disabled={editing}
                onClick={(e) => (targets.length === 1 ? onSend(targets[0]) : setMenu({ at: under(e), title: t("menu.sendTo", { name: "…" }), items: sendItems(targets, (to) => onSend(to)) }))}
              >
                {targets.length === 1 ? sendLabel(targets[0]) : t("menu.sendTo", { name: "…" })}
              </button>
            ) : null}
            {/* (gone while its form, or the choice of a cover, is what the page shows) */}
            {form || covers ? null : (
              <button type="button" className="secondary book-edit" onClick={startForm} disabled={busy}>
                {t("book.edit")}
              </button>
            )}
            {naming && shelves ? (
              <NameForm
                action={t("shelves.create")}
                onCancel={() => setNaming(false)}
                onName={async (name) => {
                  const shelf = await shelves.create(name, null, [id]);
                  if (shelf) sayPut(shelf, [id], true);
                  setNaming(false);
                }}
              />
            ) : null}
          </div>
          {menu ? <ContextMenu menu={menu} onClose={() => setMenu(null)} /> : null}
        </aside>

        {covers ? (
          <section className="book-covers" id="t-covers-panel" aria-labelledby="t-covers" ref={coversPanel}>
            <div className="section-head">
              <h2 id="t-covers" tabIndex={-1}>
                {t("sort.cover")}
              </h2>
              <span className="muted small" role="status">
                {covers.searching
                  ? `${t("book.coverSearching")} ${covers.source}`
                  : covers.found?.current
                    ? t("sort.coverCurrentSize", { size: coverSize(covers.found.current) })
                    : own?.cover
                      ? t("sort.coverCurrentSize", { size: coverSize(own.cover) })
                      : ""}
                {own?.cover?.enhancedFrom ? ` · ${t("cover.enhanced", { size: coverSize(own.cover.enhancedFrom) })}` : ""}
              </span>
            </div>
            {covers.searching ? <progress className="book-covers-progress" /> : null}
            {covers.found?.warnings.length ? (
              <div className="banner banner-error" role="alert">
                <ul className="sort-warnings">
                  {covers.found.warnings.map((warning, i) => (
                    <li key={i}>{renderMessage(t, warning)}</li>
                  ))}
                </ul>
              </div>
            ) : null}
            {covers.found?.covers.length ? (
              <div className="cover-choices" role="radiogroup" aria-labelledby="t-covers">
                {covers.found.covers.map((c) => (
                  <CoverTile key={c.key} thumb={c.thumb} checked={covers.chosen === c.key} onChoose={() => setCovers({ ...covers, chosen: c.key })} onView={() => setViewing(c.key)}>
                    <span className="small">
                      <strong>
                        {nf.format(c.w)} × {nf.format(c.h)}
                      </strong>
                      <br />
                      <span className="muted">{coverLabel(t, c)}</span>
                    </span>
                    {c.key === covers.found?.recommended ? <span className="badge-ok">{t("sort.coverRecommended")}</span> : null}
                  </CoverTile>
                ))}
              </div>
            ) : covers.found ? (
              <p className="muted">{t("book.coverNoneOnline")}</p>
            ) : null}
            <div className="book-form-actions">
              <button type="button" className="secondary" onClick={pickCover} disabled={busy}>
                {t("book.coverFromFile")}
              </button>
              {b.hasCover ? (
                <button type="button" className="secondary danger" onClick={() => deleteCover(null)} disabled={busy}>
                  {t("book.coverDelete")}
                </button>
              ) : null}
              <span className="book-form-gap" />
              <button type="button" className="secondary" onClick={closeCovers} disabled={busy}>
                {t("book.cancel")}
              </button>
              <button type="button" className="secondary" onClick={reserveCover} disabled={busy || !covers.chosen}>
                {t("sort.coverReserve")}
              </button>
              <button type="button" className="primary" onClick={useCover} disabled={busy || !covers.chosen}>
                {t("book.coverUse")}
              </button>
            </div>
            {spares.length ? (
              <div className="book-spare-box">
                <h3 className="small">{t("book.spareCovers")}</h3>
                <div className="book-spares">
                  {spares.map((spare) => (
                    <div key={spare.name} className="book-spare">
                      <button type="button" className="cover-zoom" onClick={() => setViewing(`spare:${spare.name}`)} aria-label={t("cover.view")} title={t("cover.view")}>
                        <img src={spareThumb(spare)} alt="" />
                      </button>
                      <span className="muted small">
                        {nf.format(spare.w)} × {nf.format(spare.h)}
                      </span>
                      <button type="button" className="secondary small" onClick={() => takeSpare(spare.name)} disabled={busy}>
                        {t("book.useSpare")}
                      </button>
                      <button
                        type="button"
                        className="link small"
                        onClick={() => deleteCover(spare.name)}
                        disabled={busy}
                        aria-label={`${t("cover.delete")} · ${nf.format(spare.w)} × ${nf.format(spare.h)}`}
                      >
                        {t("cover.delete")}
                      </button>
                    </div>
                  ))}
                </div>
                <p className="muted small">{t("book.spareHint")}</p>
              </div>
            ) : null}
            {/* what is said of the cover engine: here, where covers are chosen */}
            {onPhone() ? null : (
              <CoverSharpen
                id={id}
                disabled={busy}
                stamp={coverStamp}
                onDone={() => {
                  // the cover as it was is in reserve now
                  void reload();
                  loadSpares();
                }}
              />
            )}
          </section>
        ) : form ? (
          <main className="book-main">
            <h1 className="sr-only" id={formId}>
              {t("book.formHeading", { title: b.title })}
            </h1>
            <form
              className="panel book-form"
              aria-labelledby={formId}
              onSubmit={(e) => {
                e.preventDefault();
                save();
              }}
            >
              {field("title", t("book.formTitle"), { wide: true })}
              <label className="book-field book-field-wide">
                <span>{t("book.formAuthors")}</span>
                <NameBox kind="authors" label={t("book.formAuthors")} separator={/\n/} value={form.authors} onText={(authors) => setForm((f) => (f ? { ...f, authors } : f))}>
                  {(box, onText) => <textarea dir="auto" rows={Math.max(2, form.authors.split("\n").length)} {...box} onChange={(e) => onText(e.currentTarget.value)} />}
                </NameBox>
                <span className="muted small">{t("book.formAuthorsHint")}</span>
              </label>
              {field("series", t("book.formSeries"), { names: "series" })}
              {field("seriesIndex", t("book.formSeriesNumber"))}
              {field("cycle", t("book.formCycle"), { hint: t("book.formCycleHint"), names: "cycles" })}
              {field("cycleIndex", t("book.formCycleNumber"))}
              {field("published", t("book.formPublished"), { hint: t("book.formPublishedHint") })}
              {field("publisher", t("book.publisher"), { names: "publishers" })}
              <label className="book-field">
                <span>{t("book.formLanguage")}</span>
                <select value={form.language} onChange={(e) => setForm({ ...form, language: e.currentTarget.value })}>
                  <option value="">{t("book.formLanguageNone")}</option>
                  {[...new Set([...(form.language ? [form.language] : []), ...LANGUAGE_CODES])].map((code) => (
                    <option key={code} value={code}>
                      {languageName(code)}
                    </option>
                  ))}
                </select>
              </label>
              <div className="book-field">
                <span id="t-rating">{t("book.rating")}</span>
                <StarsChoice value={Math.round(form.rating)} onChange={(n) => setForm({ ...form, rating: n ?? 0 })} labelledBy="t-rating" />
              </div>
              {field("tags", t("book.formTags"), { hint: t("book.formTagsHint"), wide: true, names: "tags", separator: COMMAS })}
              {fields.length ? (
                <Suspense fallback={null}>
                  <FieldInputs fields={fields} books={[b]} drafts={form.own} onDraft={(own, typed) => setForm((f) => (f ? { ...f, own: { ...f.own, [own]: typed ?? "" } } : f))} />
                </Suspense>
              ) : null}
              <label className="book-field book-field-wide">
                <span>{t("book.formSummary")}</span>
                <textarea dir="auto" rows={10} value={form.summary} onChange={(e) => setForm({ ...form, summary: e.currentTarget.value })} />
                <span className="muted small">{t("book.formSummaryHint")}</span>
              </label>
              <div className="book-form-actions book-form-foot" ref={atPageFoot}>
                <button type="button" className="secondary" onClick={() => setForm(null)} disabled={working}>
                  {t("book.cancel")}
                </button>
                <button type="submit" className="primary" disabled={busy}>
                  {t("book.save")}
                </button>
              </div>
            </form>
          </main>
        ) : (
          <main className="book-main">
            {asking && b.read === "read" ? (
              <Suspense fallback={null}>
                <RatingCard
                  book={b}
                  day="none"
                  onChanged={(now) => {
                    onChanged(now);
                    void load();
                  }}
                  onClose={() => setAsking(false)}
                />
              </Suspense>
            ) : null}
            <header className="book-heading">
              <h1>
                <bdi>{b.title}</bdi>
              </h1>
              {b.authors.length ? (
                <p className="book-authors">
                  {b.authors.map((author, i) => (
                    <Fragment key={author}>
                      {i ? " " : ""}
                      <span className="book-author">
                        <button type="button" className="link" onClick={() => onOpenShelf("author", author)}>
                          <bdi>{author}</bdi>
                        </button>
                        {i < b.authors.length - 1 ? "," : ""}
                      </span>
                    </Fragment>
                  ))}
                </p>
              ) : null}
              {b.series || cycle ? (
                <p className="book-series">
                  {b.series ? (
                    <button type="button" className="link" onClick={() => onOpenSeries(b.series!)}>
                      <bdi>{seriesText(t, b.series, b.seriesIndex)}</bdi>
                    </button>
                  ) : null}
                  {b.series && cycle ? <span aria-hidden="true"> · </span> : null}
                  {cycle ? (
                    <button type="button" className="link" onClick={() => (b.series ? onOpenSeries(b.series, cycle.value) : onOpenShelf("cycle", cycle.value))}>
                      <bdi>{seriesText(t, cycle.value, cycle.index)}</bdi>
                    </button>
                  ) : null}
                </p>
              ) : null}
              {edition.length ? (
                <p className="book-edition">
                  {edition.map((part, i) => (
                    <Fragment key={i}>
                      {i ? <span aria-hidden="true"> · </span> : null}
                      <bdi>{part}</bdi>
                    </Fragment>
                  ))}
                </p>
              ) : null}
              <div className="book-rating" role="radiogroup" aria-label={t("book.rating")} aria-describedby={stars ? undefined : "book-unrated"}>
                {[1, 2, 3, 4, 5].map((n) => (
                  <button
                    key={n}
                    type="button"
                    role="radio"
                    className="book-star"
                    aria-checked={Math.round(stars) === n}
                    aria-label={t("book.stars", { count: n, n: nf.format(n) })}
                    title={t("book.stars", { count: n, n: nf.format(n) })}
                    data-on={n <= Math.round(stars) || undefined}
                    onClick={() => rate(n)}
                    disabled={busy}
                  >
                    <span aria-hidden="true">{n <= Math.round(stars) ? "★" : "☆"}</span>
                  </button>
                ))}
                {stars ? null : (
                  <span id="book-unrated" className="book-unrated">
                    {t("book.formRatingNone")}
                  </span>
                )}
              </div>
              {b.read === "aside" ? <p className="muted book-aside">{t("readingLife.aside")}</p> : null}
              {b.read === "read" || details.finished?.length ? (
                <Suspense fallback={null}>
                  <FinishedDays days={details.finished ?? []} busy={busy} onDays={(days) => void change(() => setFinished(id, days), sayWhat({ kind: "finished", count: 1, name: b.title }))} />
                </Suspense>
              ) : null}
              {b.tags.length ? <BookTags key={id} tags={b.tags} onOpenTag={onOpenTag} /> : null}
              {ownLines.length ? (
                <dl className="book-own">
                  {ownLines.map(({ field: f, said }) => (
                    <div key={f.id}>
                      <dt>
                        <bdi>{f.name}</bdi>
                      </dt>
                      <dd dir="auto">
                        {f.stars && said.startsWith("★") ? (
                          <span role="img" aria-label={t("book.stars", { count: said.length, n: nf.format(said.length) })}>
                            {said}
                          </span>
                        ) : (
                          said
                        )}
                      </dd>
                    </div>
                  ))}
                </dl>
              ) : null}
            </header>

            <section className="book-files" aria-labelledby="t-files">
              <h2 id="t-files" className="book-part-head">
                {t("book.files")}
              </h2>
              {details.files.length ? (
                <ul className="book-file-list">
                  {details.files.map((f) => (
                    <li key={f.name} className="book-file" title={f.converted ? `${f.name} — ${f.converted.engine}` : f.name}>
                      <strong className="book-file-format">{f.format}</strong>
                      <span className="book-file-size">{fmtBytes(f.size)}</span>
                      <span className="muted small book-file-from">{f.converted ? t("convert.from", { format: f.converted.from }) : ""}</span>
                      <button
                        type="button"
                        className="chip book-more"
                        aria-haspopup="menu"
                        hidden={!fileMenu(f).length}
                        aria-label={`${t("selection.more")} · ${f.format}`}
                        title={t("selection.more")}
                        onClick={(e) => setMenu({ at: under(e), title: `${rtl}${f.format} · ${fmtBytes(f.size)}`, items: fileMenu(f) })}
                      >
                        <span aria-hidden="true">⋯</span>
                      </button>
                    </li>
                  ))}
                </ul>
              ) : null}
              <button type="button" className="secondary book-attach" onClick={pickFiles} disabled={busy}>
                {t("attach.open")}
              </button>
            </section>

            {details.description ? (
              <section className="book-summary-part" aria-labelledby="t-summary">
                <h2 id="t-summary" className="book-part-head">
                  {t("sort.fields.comments")}
                </h2>
                <div
                  id="t-summary-text"
                  className="book-summary"
                  data-folded={(longSummary && !wholeSummary) || undefined}
                  dir="auto"
                  dangerouslySetInnerHTML={{ __html: safeSummary(details.description) }}
                />
                {longSummary ? (
                  <button type="button" className="link small book-summary-more" aria-expanded={wholeSummary} aria-controls="t-summary-text" onClick={() => setWholeSummary((w) => !w)}>
                    {wholeSummary ? t("book.summaryLess") : t("book.summaryMore")}
                  </button>
                ) : null}
              </section>
            ) : null}

            {sources.length || identifiers.length || addedOn ? (
              <details className="book-about">
                <summary>{t("book.sources")}</summary>
                {sources.length ? (
                  <ul className="book-sources">
                    {sources.map(([name, source]) => (
                      <li key={name}>
                        <span>{labelOf(name)}</span> <span className="muted">— {renderSource(t, source)}</span>
                      </li>
                    ))}
                  </ul>
                ) : null}
                {identifiers.length ? (
                  <dl className="book-identifiers">
                    {identifiers.map(([kind, value]) => (
                      <Fragment key={kind}>
                        <dt>{identifierName(kind)}</dt>
                        <dd dir="ltr">{value}</dd>
                      </Fragment>
                    ))}
                  </dl>
                ) : null}
                {addedOn ? <p className="muted small">{t("book.added", { date: addedOn })}</p> : null}
              </details>
            ) : null}

            {b.series && lines && events ? <SeriesVolumes lib={lib} series={b.series} book={b} lines={lines} events={events} onOpenBook={onOpenBook} onOpenSeries={onOpenSeries} /> : null}
          </main>
        )}
      </div>
    </>
  );
}

/** How many of a book's tags are shown before the others are asked for. */
const FIRST_TAGS = 6;

/** The book's tags, each a link to its page: the first six, then how many others, which unfold. */
function BookTags({ tags, onOpenTag }: { tags: string[]; onOpenTag?: (tag: string) => void }) {
  const { t, i18n } = useTranslation();
  const [all, setAll] = useState(false);
  const others = tags.length - FIRST_TAGS;
  return (
    <ul className="book-tags" aria-label={t("sort.fields.tags")}>
      {(all ? tags : tags.slice(0, FIRST_TAGS)).map((tag) => (
        <li key={tag}>
          {onOpenTag ? (
            <button type="button" className="chip book-tag" onClick={() => onOpenTag(tag)}>
              <bdi>{tag}</bdi>
            </button>
          ) : (
            <span className="chip book-tag">
              <bdi>{tag}</bdi>
            </span>
          )}
        </li>
      ))}
      {others > 0 ? (
        <li key="others">
          <button type="button" className="link small book-tags-more" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? t("book.summaryLess") : t("book.moreTags", { count: others, n: new Intl.NumberFormat(i18n.language).format(others) })}
          </button>
        </li>
      ) : null}
    </ul>
  );
}

/**
 * The volumes of the book's series, as small covers, in the series' order: the question the
 * series' page asks of the index (`useSeriesPage.ts`). Shown when the library holds more than this
 * one. All of them are there: a long series scrolls in its own box, brought to the volume shown.
 * One stop of Tab, at that volume; the arrows go from one to the next, as on the wall.
 */
function SeriesVolumes({
  lib,
  series,
  book,
  lines,
  events,
  onOpenBook,
  onOpenSeries,
}: {
  lib: LibraryView;
  series: string;
  book: Book;
  lines: LineSource;
  events: LibraryEvents;
  onOpenBook?: (id: number) => void;
  onOpenSeries: (name: string) => void;
}) {
  const { i18n } = useTranslation();
  const ids = useBooksAsked(true, lib, { series }, "series", false, i18n.language, events);
  const shown = useLinesOf(lines, ids ?? NO_IDS);
  useEffect(() => {
    if (ids?.length) lines.need(ids, "volumes");
  });
  const list = useRef<HTMLOListElement>(null);
  // the volume the keyboard is on: the one shown until it goes to another
  const [cursor, setCursor] = useState<number | null>(null);
  const stop = cursor !== null && ids?.includes(cursor) ? cursor : book.id;
  // the volume shown in the middle of the box (the page itself does not move)
  const many = ids?.length ?? 0;
  useLayoutEffect(() => {
    const box = list.current;
    const here = box?.querySelector<HTMLElement>("[data-here]");
    if (box && here) box.scrollTop = here.offsetTop - (box.clientHeight - here.offsetHeight) / 2;
  }, [many, book.id]);
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.altKey || e.metaKey || e.shiftKey || (e.ctrlKey && e.key !== "Home" && e.key !== "End")) return;
    const covers = [...(list.current?.querySelectorAll<HTMLElement>(".book-volume-cover") ?? [])];
    const at = covers.indexOf(e.target as HTMLElement);
    if (at < 0 || !list.current) return;
    // as many columns as there are volumes on the first line
    const top = covers[0].offsetTop;
    const wrap = covers.findIndex((one) => one.offsetTop !== top);
    const cols = wrap < 0 ? covers.length : wrap;
    const page = Math.floor(list.current.clientHeight / (covers[0].parentElement?.offsetHeight || 1));
    const to = nextIndex(e.key, at, covers.length, cols, { page, rtl: getComputedStyle(list.current).direction === "rtl", ctrl: e.ctrlKey });
    if (to === null) {
      if (e.key.startsWith("Arrow")) e.preventDefault();
      return;
    }
    e.preventDefault();
    covers[to].focus();
  };
  if (!ids || ids.length < 2) return null;
  return (
    <section className="book-volumes" aria-labelledby="t-volumes">
      <h2 id="t-volumes" className="book-part-head">
        <button type="button" className="link" onClick={() => onOpenSeries(series)}>
          <bdi>{series}</bdi>
        </button>
      </h2>
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- the arrow keys of the volumes, caught once for all of them */}
      <ol ref={list} className="book-volume-list" onKeyDown={onKeyDown}>
        {ids.map((volumeId) => {
          const volume = volumeId === book.id ? book : shown.get(volumeId);
          const thumb = volume ? thumbUrl(lib, volume) : null;
          const number = volume ? fmtIndex(volume.seriesIndex) : "";
          const here = volumeId === book.id;
          const face = thumb ? (
            <img src={thumb} alt="" loading="lazy" />
          ) : (
            <span className="book-volume-plain" dir="auto">
              <span>{volume?.title ?? ""}</span>
            </span>
          );
          return (
            <li key={volumeId} className="book-volume" data-here={here || undefined}>
              <button
                type="button"
                className="book-volume-cover"
                // (the one shown leads nowhere: it is where the keyboard comes to the strip)
                aria-current={here ? "page" : undefined}
                aria-disabled={here || undefined}
                tabIndex={volumeId === stop ? 0 : -1}
                onFocus={() => setCursor(volumeId)}
                onClick={here ? undefined : () => onOpenBook?.(volumeId)}
                disabled={!here && !onOpenBook}
                title={volume?.title}
                aria-label={volume ? `${number ? `${number}. ` : ""}${volume.title}` : "…"}
              >
                {face}
              </button>
              <span className="small muted book-volume-number" aria-hidden="true">
                {number}
              </span>
            </li>
          );
        })}
      </ol>
    </section>
  );
}

/** No book: what a series not asked yet holds. */
const NO_IDS: readonly number[] = [];
