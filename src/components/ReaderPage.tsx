import { useLatest } from "../latest";
import { confirmFirst } from "../dialogs";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Book, ConvertPlan, LibraryView, ReaderDevice, ReaderProfile, SendReport } from "../types";
import { errorMessage, fmtBytes, normalize, thumbUrl } from "../library";
import { addedByHand, heldCount, readerColor, readerLabel, type KnownReader, type ReaderBook } from "../readers";
import { seriesText } from "../sorting";
import type { Filters } from "../finding";
import { WALL_ORDERS, askIndex } from "../asking";
import type { AuthorLine, Listed, SeriesLine } from "../questions";
import { sayFailed } from "../messages";
import type { SettingsPart } from "../view";
import { conversionsAsked, sendBooks } from "../sending";
import { drawnSaid } from "../useConvert";
import { BOXES, useTicking } from "../useTicking";
import { Asks, type Ask } from "./Asks";
import { Beginning } from "./Beginning";
import { READ_MARKS } from "./BookCard";
import { ReaderPerson } from "./People";
import { ReaderBooks } from "./ReaderBooks";

/** The orders the books to send can be listed in. */
type ListOrder = "added" | "title" | "author" | "series" | "cycle";
const LIST_ORDERS: [ListOrder, string][] = [
  ["added", "library.sort.added"],
  ["title", "library.sort.title"],
  ["author", "library.sort.author"],
  ["series", "sort.fields.series"],
  ["cycle", "sort.fields.cycle"],
];

/** Rows of the list of books to send drawn at first, and added each time its end comes into view. */
const READER_ROWS = 200;

/** What a reader holds, as `device_shelf` answers. */
interface Shelf {
  books: ReaderBook[];
  /** Books just marked read in the library. */
  markedRead: number[];
  latestFirmware: string | null;
  /** The books just marked read, as the library holds them now. */
  marked: Book[];
  /** The reader takes files: books can be removed from it (absent: it does). */
  writable?: boolean;
}

interface Props {
  lib: LibraryView | null;
  /** The readers the library knows (for their colours, and to list them when none is plugged in). */
  readers: KnownReader[];
  /** Opens a part of Settings: "My library" when there is none, the readers' colours. */
  onOpenSettings: (part: SettingsPart) => void;
  /** Books were marked read: those books as they are now (the rest of the library is as it was). */
  onBooksChanged: (books: Book[]) => void;
  /** What a reader holds changed: the dots on the covers are worked out again. */
  onReadersChanged: () => void;
  /** Books of the reader were added to the library: they join the library shown. */
  onBooksAdded: (books: Book[]) => void;
}

/**
 * A reader that is a disk the system can eject: not one that speaks MTP (nothing to eject), nor a
 * disk of the computer used as a reader on the user's word (it is not unplugged).
 */
function ejectable(device: ReaderDevice | null): boolean {
  return !!device && device.transport !== "mtp" && !device.fixed;
}

/** "4.38.23852" is newer than "4.31.19086". */
function newer(candidate: string, current: string): boolean {
  const parts = (text: string) => text.split(".").map((n) => Number(n) || 0);
  const [a, b] = [parts(candidate), parts(current)];
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  }
  return false;
}

/**
 * What the reader plugged in holds, kept when the page is left: coming back to the page does not
 * read the reader again while it stays plugged in. `lib` is the library the contents were read
 * against; when it has changed since, they are read again, out of sight.
 */
let kept: { key: string; shelf: Shelf; sentNow: Set<number>; lib: LibraryView | null } | null = null;
let watching = 0;

/** While the page is closed, forgets what was kept as soon as the reader is unplugged. */
function watchUnplugged() {
  if (watching || !kept) return;
  watching = window.setInterval(() => {
    if (!kept) {
      stopWatching();
      return;
    }
    invoke<ReaderDevice[]>("devices")
      .then((found) => {
        if (kept && !found.some((d) => d.key === kept!.key)) kept = null;
      })
      // (asked again in three seconds: the page, when shown, says what fails)
      .catch(() => {});
  }, 3000);
}

function stopWatching() {
  window.clearInterval(watching);
  watching = 0;
}

const CHANGED_LABELS: Record<string, string> = {
  title: "sort.fields.title",
  authors: "sort.fields.authors",
  series: "sort.fields.series",
  cover: "sort.cover",
  summary: "sort.fields.comments",
  read: "book.read",
};

export function ReaderPage({ lib, readers, onOpenSettings, onBooksChanged, onReadersChanged, onBooksAdded }: Props) {
  const { t, i18n } = useTranslation();
  const [devices, setDevices] = useState<ReaderDevice[] | null>(null);
  const [profiles, setProfiles] = useState<ReaderProfile[]>([]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [showAll, setShowAll] = useState(false);
  const [order, setOrder] = useState<ListOrder>("added");
  const [picked, setPicked] = useState<Set<number>>(new Set());
  // a transfer under way: how far it is, when it began, and whether it refreshes books already there
  // a sending running from this page (how far it is: `underWay.ts`)
  const [sending, setSending] = useState<{ refresh: boolean } | null>(null);
  // (`root`: the reader the books were sent to, which may be gone by the time the report is read)
  const [report, setReport] = useState<(SendReport & { refresh: boolean; root: string }) | null>(null);
  const [error, setError] = useState<unknown>(null);
  // what the reader holds: read once when it is plugged in, and again on request
  const [shelf, setShelf] = useState<Shelf | null>(() => kept?.shelf ?? null);
  // "shown" while the user waits for it; "quiet" when what was kept stays on screen meanwhile
  const [reading, setReading] = useState<"shown" | "quiet" | null>(null);
  const [marked, setMarked] = useState(0);
  const shelfOf = useRef<string | null>(kept?.key ?? null);
  // the library the contents were read against
  const shelfLib = useRef<LibraryView | null>(kept?.lib ?? null);
  // what was kept was read against another library: read again, out of sight
  const stale = useRef(!!kept && kept.lib !== lib);
  const libNow = useLatest(lib);
  // books put on the reader since its contents were read
  const [sentNow, setSentNow] = useState<Set<number>>(() => kept?.sentNow ?? new Set());

  // the page closes: what was read is kept until the reader is unplugged
  useEffect(() => {
    stopWatching();
    return watchUnplugged;
  }, []);
  useEffect(() => {
    if (shelf && shelfOf.current) kept = { key: shelfOf.current, shelf, sentNow, lib: shelfLib.current };
  }, [shelf, sentNow]);
  const [ejecting, setEjecting] = useState(false);
  const [ejected, setEjected] = useState(false);
  // what sending each book to this reader takes when it is more than a copy
  const [plans, setPlans] = useState<Map<number, ConvertPlan>>(new Map());
  const canSend = !!lib;

  // devices plugged in that may not be e-readers (phones, tablets): offered, not used
  const [others, setOthers] = useState<ReaderDevice[]>([]);
  // devices plugged in that stopped answering: to be unplugged and plugged in again
  const [stuck, setStuck] = useState<string[]>([]);
  // devices plugged in that the system or another program keeps to itself (Linux, macOS)
  const [refused, setRefused] = useState<{ name: string; why: "denied" | "held" }[]>([]);
  // "Search again" pressed and still no reader: which ones are known, and those that are not a disk, are said
  const [searched, setSearched] = useState(false);

  const refresh = useCallback(async () => {
    invoke<ReaderDevice[]>("devices_other")
      .then(setOthers)
      // (asked again with the readers, below, whose failure is said: these three only add to them)
      .catch(() => setOthers([]));
    invoke<string[]>("devices_stuck")
      .then(setStuck)
      .catch(() => setStuck([]));
    invoke<{ name: string; why: "denied" | "held" }[]>("devices_refused")
      .then(setRefused)
      .catch(() => setRefused([]));
    try {
      setDevices(await invoke<ReaderDevice[]>("devices"));
    } catch (e) {
      setError(e);
      setDevices([]);
    }
  }, []);

  /** Uses a device that may not be an e-reader as one, or stops using it as one. */
  const allow = async (key: string, allowed: boolean) => {
    try {
      await invoke("device_allow", { key, allowed });
      await refresh();
    } catch (e) {
      setError(e);
    }
  };

  // Look for a reader when the page opens, then every few seconds: plugging one in is enough.
  useEffect(() => {
    if (!canSend) return;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the reader is looked for when the page opens
    refresh();
    const timer = window.setInterval(() => {
      if (!document.hidden) refresh();
    }, 5000);
    return () => window.clearInterval(timer);
  }, [canSend, refresh]);

  useEffect(() => {
    invoke<ReaderProfile[]>("device_profiles")
      .then(setProfiles)
      .catch((e) => sayFailed(t("said.profilesNotRead"), e));
  }, [t]);

  const device = devices?.find((d) => d.root === chosen) ?? devices?.[0] ?? null;
  const known = readers.find((r) => r.key === device?.key);
  const deviceKey = device?.key ?? null;
  const deviceRoot = device?.root ?? null;
  const deviceFamily = device?.profile ?? null;

  /** Reads what the reader holds; what was read on it is marked in the library. */
  const readShelf = useCallback(
    async (key: string, root: string, quiet = false) => {
      shelfOf.current = key;
      setReading(quiet ? "quiet" : "shown");
      setError(null);
      try {
        const found = await invoke<Shelf>("device_shelf", { root });
        if (shelfOf.current !== key) return;
        shelfLib.current = libNow.current;
        setShelf(found);
        setSentNow(new Set());
        setMarked(found.markedRead.length);
        if (found.marked.length) onBooksChanged(found.marked);
        onReadersChanged();
      } catch (e) {
        if (shelfOf.current === key) setError(e);
      } finally {
        if (shelfOf.current === key) setReading(null);
      }
    },
    [onBooksChanged, onReadersChanged, libNow],
  );

  useEffect(() => {
    // the readers plugged in are not known yet: what was kept stays on screen
    if (devices === null) return;
    if (!deviceKey || !deviceRoot) {
      shelfOf.current = null;
      kept = null;
      // eslint-disable-next-line react-hooks/set-state-in-effect -- no reader, no shelf of it
      setShelf(null);
      setReading(null);
      return;
    }
    if (shelfOf.current === deviceKey) {
      if (stale.current) {
        stale.current = false;
        readShelf(deviceKey, deviceRoot, true);
      }
      return;
    }
    stale.current = false;
    setShelf(null);
    setMarked(0);
    setEjected(false);
    setReport(null);
    readShelf(deviceKey, deviceRoot);
  }, [devices, deviceKey, deviceRoot, readShelf]);

  // what each book needs on this reader; asked again when the library changes (a book converted)
  // and when the user names the reader's family, which decides its formats
  if ((!deviceRoot || !canSend) && plans.size) setPlans(new Map());
  useEffect(() => {
    if (!deviceRoot || !canSend) return;
    let current = true;
    invoke<ConvertPlan[]>("convert_plans", { root: deviceRoot })
      .then((found) => current && setPlans(new Map(found.map((p) => [p.book, p]))))
      .catch((e) => {
        if (!current) return;
        setPlans(new Map());
        sayFailed(t("said.plansNotRead"), e);
      });
    return () => {
      current = false;
    };
  }, [deviceRoot, deviceFamily, canSend, lib, t]);

  /** The format a book will be converted into before it is sent, if it will be. */
  const conversion = (book: Book) => {
    const plan = plans.get(book.id);
    return plan?.kind === "convert" ? plan : null;
  };
  /** Whether this reader opens one of the book's formats, or will once the book is converted. */
  const readable = (book: Book) => !!device && (book.formats.some((f) => device.formats.includes(f)) || !!conversion(book));
  /** What is said under a book: who wrote it, or what sending it takes. */
  const formatNote = (book: Book) => {
    const plan = conversion(book);
    // a KEPUB for a Kobo: said in passing, the book is sent all the same
    if (plan?.kind === "convert" && plan.why === "better") return t("reader.asFormat", { who: titleOf(book), format: plan.to });
    // a PDF alone: sent as it is, unless a flowing copy is chosen when sending
    if (plan?.kind === "convert" && plan.why === "pages") return t("reader.pdfOrConvert", { who: titleOf(book), format: plan.to });
    if (plan) return t("reader.willConvert", { from: plan.from, to: plan.to });
    if (readable(book)) return titleOf(book);
    return t("reader.noFormat", { formats: book.formats.join(", ") });
  };
  /** Says which brand a disk is; Armarius remembers it for that disk. */
  const setFamily = async (family: string) => {
    if (!device) return;
    try {
      await invoke("device_set_profile", { key: device.key, profile: family === "generic" ? "" : family });
      await refresh();
    } catch (e) {
      setError(e);
    }
  };

  /** Books of the library on the reader, whoever put them there. */
  const onReader = useMemo(() => {
    const ids = new Set<number>(device?.onDevice ?? []);
    for (const b of shelf?.books ?? []) if (b.book !== null) ids.add(b.book);
    for (const id of sentNow) ids.add(id);
    return ids;
  }, [device, shelf, sentNow]);
  /** What the reader says of the reading of each book of the library. */
  const readOnReader = useMemo(() => new Map((shelf?.books ?? []).filter((b) => b.book !== null && b.read).map((b) => [b.book!, b.read!])), [shelf]);
  // the books of the reader the library has changed since: their titles as the library has them,
  // asked of the index (a book that left the library is not offered again)
  const changedOnReader = useMemo(() => (shelf?.books ?? []).filter((b) => b.book !== null && b.outdated.length > 0 && !sentNow.has(b.book)), [shelf, sentNow]);
  const [inLibrary, setInLibrary] = useState<Map<number, Book> | null>(null);
  useEffect(() => {
    const ids = changedOnReader.map((b) => b.book!);
    if (!lib || !ids.length) return;
    let live = true;
    invoke<Book[]>("library_lines", { ids }).then(
      (books) => live && setInLibrary(new Map(books.map((b) => [b.id, b]))),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [lib, changedOnReader]);
  const outdated = useMemo(() => (inLibrary ? changedOnReader.filter((b) => inLibrary.has(b.book!)) : []), [changedOnReader, inLibrary]);

  // The books the words typed find, in the order chosen: asked of the index (the library's own
  // search, as on the library's page).
  const typed = query.trim();
  const [found, setFound] = useState<{ key: string; ids: number[] } | null>(null);
  const foundKey = JSON.stringify([typed, order, i18n.language]);
  useEffect(() => {
    if (!lib) return;
    let live = true;
    const asked = order === "series" || order === "cycle" ? { order, descending: false } : WALL_ORDERS[order];
    askIndex({ query: typed, filters: {}, order: asked.order, descending: asked.descending, relevance: false, language: i18n.language }).then(
      (answer) => live && setFound({ key: foundKey, ids: answer.ids }),
      (e) => live && setError(e),
    );
    return () => {
      live = false;
    };
  }, [lib, typed, order, foundKey, i18n.language]);
  // the authors and the series whose name holds what is typed (offered under the search, and the one typed in full)
  const [names, setNames] = useState<{ typed: string; authors: string[]; series: string[] }>({ typed: "", authors: [], series: [] });
  useEffect(() => {
    if (!lib || !typed) return;
    let live = true;
    const question = { query: typed, order: "name", language: i18n.language, from: 0, count: 50 };
    Promise.all([invoke<Listed<AuthorLine>>("library_authors", { question }), invoke<Listed<SeriesLine>>("library_series", { question })]).then(
      ([authors, series]) => live && setNames({ typed, authors: authors.rows.map((a) => a.name), series: series.rows.map((s) => s.name) }),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [lib, typed, i18n.language]);
  /** The author or the series typed in full: its books are shown on both sides. */
  const focus = useMemo(() => {
    const q = normalize(query);
    if (!q || names.typed !== typed) return null;
    const author = names.authors.find((a) => normalize(a) === q);
    if (author) return { kind: "author" as const, name: author };
    const series = names.series.find((s) => normalize(s) === q);
    return series ? { kind: "series" as const, name: series } : null;
  }, [query, typed, names]);
  // the books of that author (in reading order) or of that series (by their numbers), asked of the index
  const [compared, setCompared] = useState<Book[]>([]);
  const focusKey = focus ? `${focus.kind}\n${focus.name}` : null;
  if ((!focus || !lib) && compared.length) setCompared([]);
  useEffect(() => {
    if (!focus || !lib) return;
    let live = true;
    const filters: Filters = focus.kind === "author" ? { author: focus.name } : { series: focus.name };
    askIndex({ query: "", filters, order: focus.kind === "author" ? "reading" : "series", descending: false, relevance: false, language: i18n.language })
      .then((asked) => (asked.ids.length ? invoke<Book[]>("library_lines", { ids: asked.ids }) : []))
      .then(
        (books) => live && setCompared(books),
        (e) => live && setError(e),
      );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- asked again when the focus changes by name, not at each drawing
  }, [focusKey, lib, i18n.language]);
  /** Books of that author on the reader that the library does not have. */
  const strangers = useMemo(() => {
    if (!focus || focus.kind !== "author" || !shelf) return [];
    const name = normalize(focus.name);
    return shelf.books.filter((b) => b.book === null && b.authors.some((a) => normalize(a) === name));
  }, [focus, shelf]);

  // every book that matches is listed (what is not shown could not be chosen): its numbers, and
  // the lines of the rows reached as the list is scrolled
  const matching = useMemo(() => {
    if (!lib || focus || !found || found.key !== foundKey) return [];
    return showAll ? found.ids : found.ids.filter((id) => !onReader.has(id));
  }, [lib, focus, found, foundKey, showAll, onReader]);
  const [rowsShown, setRowsShown] = useState(READER_ROWS);
  const [rows, setRows] = useState<{ lib: LibraryView | null; books: Map<number, Book> }>({ lib: null, books: new Map() });
  const rowsAsked = useRef<{ lib: LibraryView | null; ids: Set<number> }>({ lib: null, ids: new Set() });
  const reached = useMemo(() => matching.slice(0, rowsShown), [matching, rowsShown]);
  useEffect(() => {
    if (!lib) return;
    if (rowsAsked.current.lib !== lib) rowsAsked.current = { lib, ids: new Set() };
    const mine = rowsAsked.current;
    const wanted = reached.filter((id) => !mine.ids.has(id));
    if (!wanted.length) return;
    for (const id of wanted) mine.ids.add(id);
    invoke<Book[]>("library_lines", { ids: wanted }).then(
      (books) =>
        setRows((was) => {
          const kept = was.lib === lib ? was.books : new Map<number, Book>();
          return { lib, books: new Map([...kept, ...books.map((b) => [b.id, b] as const)]) };
        }),
      (e) => setError(e),
    );
  }, [reached, lib]);
  const shown = rows.lib === lib ? reached.flatMap((id) => rows.books.get(id) ?? []) : [];
  // (more rows once the end of those shown comes into view)
  const listEnd = useRef<HTMLLIElement>(null);
  useEffect(() => {
    const end = listEnd.current;
    if (!end || typeof IntersectionObserver === "undefined") return;
    const seen = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) setRowsShown((n) => n + READER_ROWS);
    });
    seen.observe(end);
    return () => seen.disconnect();
  }, [shown.length]);
  /** Whether a book of the list can be sent, its line come or not (by its plan: a book with none is sent as it is). */
  const readableId = (id: number) => {
    const book = rows.books.get(id);
    if (book) return readable(book);
    const plan = plans.get(id);
    return !!device && canSend && (plan === undefined || plan.kind === "convert");
  };
  const nf = new Intl.NumberFormat(i18n.language);
  const count = (key: string, n: number, more?: Record<string, unknown>) => t(key, { count: n, n: nf.format(n), ...more });

  // A box ticked alone, or with Shift every line from the last one clicked (the arrows too): in the
  // list, the lines not drawn yet are in the run; beside an author or a series, the covers.
  const listTicking = useTicking(picked, setPicked, matching, readableId);
  const comparedIds = useMemo(() => compared.map((b) => b.id), [compared]);
  const sendable = (id: number) => {
    const book = compared.find((b) => b.id === id);
    return !!book && !onReader.has(id) && readable(book);
  };
  const compareTicking = useTicking(picked, setPicked, comparedIds, sendable);

  /** Sends books to the reader: new ones, or ("refresh") the up-to-date copy of books already there. */
  const transfer = async (ids: number[], refreshCopies: boolean) => {
    if (!device || ids.length === 0) return;
    // books the reader cannot open are converted first, once the user said so
    const asked = refreshCopies ? { convert: false, convertPages: false } : await conversionsAsked(ids.flatMap((id) => plans.get(id) ?? []));
    setError(null);
    setReport(null);
    // How far it is, and its Stop, are with what is being done (`underWay.ts`), on every page: the
    // sending goes on when this page is left, and says how it ended in the list of messages.
    const reader = readerLabel({ name: device.name, owner: readers.find((r) => r.key === device.key)?.owner }, t("reader.title"));
    setSending({ refresh: refreshCopies });
    try {
      const result = await sendBooks({ device, reader, ids, refresh: refreshCopies, ...asked });
      if (!result) return;
      setReport({ ...result, refresh: refreshCopies, root: device.root });
      setSentNow((current) => new Set([...current, ...result.sent]));
      setPicked((current) => new Set([...current].filter((id) => !result.sent.includes(id))));
      onReadersChanged();
    } finally {
      setSending(null);
      refresh();
    }
  };

  /** Removes from the reader a book the library does not have. */
  const removeFromReader = async (book: ReaderBook) => {
    if (!device || !(await confirmFirst(t("reader.removeConfirm", { title: book.title }), { yes: t("reader.remove"), no: t("book.cancel"), danger: true }))) return;
    setError(null);
    try {
      await invoke("device_remove", { root: device.root, path: book.path });
      setShelf((current) => (current ? { ...current, books: current.books.filter((b) => b.path !== book.path) } : current));
      await refresh();
      onReadersChanged();
    } catch (e) {
      setError(e);
    }
  };

  const eject = async () => {
    if (!device) return;
    setError(null);
    setEjecting(true);
    try {
      await invoke("device_eject", { root: device.root });
      setEjected(true);
      await refresh();
    } catch (e) {
      setError(e);
    } finally {
      setEjecting(false);
    }
  };

  const forget = async (key: string) => {
    try {
      await invoke("reader_forget", { key });
      onReadersChanged();
    } catch (e) {
      setError(e);
    }
  };

  const titleOf = (book: Book) => [book.authors.join(", "), seriesText(t, book.series, book.series ? book.seriesIndex : null)].filter(Boolean).join(" · ");
  const fmtDate = (iso: string) => {
    const date = new Date(iso);
    return Number.isNaN(date.getTime()) ? iso : new Intl.DateTimeFormat(i18n.language, { dateStyle: "long" }).format(date);
  };

  if (!canSend) {
    return (
      <>
        <header className="page-head">
          <h1>{t("reader.title")}</h1>
        </header>
        <div className="banner sort-write">
          <span>{t("reader.needLibrary")}</span>
          <button type="button" className="secondary" onClick={() => onOpenSettings("library")}>
            {t("folder.bannerAction")}
          </button>
        </div>
      </>
    );
  }

  const busy = !!sending || ejecting;
  // (how far the sending is, how long is left, and its Stop, are with what is being done)
  const transferBar = sending ? (
    <p className="muted small" role="status">
      {t("work.seeBelow")}
    </p>
  ) : null;
  // what was read on the reader, and what was sent to it since
  const held = heldCount(shelf?.books ?? [], sentNow);
  const latest = shelf?.latestFirmware ?? null;

  /** The brand of a disk nobody recognised, said by the user. */
  const family = (of: ReaderDevice) => (
    <label className="book-field reader-family">
      <span>{t("reader.family")}</span>
      <select value={of.profile} onChange={(e) => setFamily(e.currentTarget.value)} disabled={busy}>
        {profiles.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name || t("reader.familyOther")}
          </option>
        ))}
      </select>
    </label>
  );

  /** One cover of the side-by-side view. */
  const tile = (book: Book, side: "library" | "reader") => {
    const thumb = lib ? thumbUrl(lib, book) : null;
    const on = onReader.has(book.id);
    const state = readOnReader.get(book.id)?.status ?? null;
    const image = thumb ? <img src={thumb} alt="" loading="lazy" draggable={false} /> : <span className="compare-noimg">{book.title}</span>;
    const caption = (
      <span className="ellipsis small" dir="auto">
        {book.series && book.seriesIndex !== null ? `${nf.format(book.seriesIndex)} · ${book.title}` : book.title}
      </span>
    );
    if (side === "library" || on) {
      return (
        <div key={book.id} className="compare-tile" title={book.title}>
          <span className="compare-cover">
            {image}
            {side === "reader" && state ? <span className="read-mark">{READ_MARKS[state]}</span> : null}
          </span>
          {caption}
        </div>
      );
    }
    const ok = readable(book);
    return (
      <button
        key={book.id}
        type="button"
        className={picked.has(book.id) ? "compare-tile compare-ghost compare-picked" : "compare-tile compare-ghost"}
        aria-pressed={picked.has(book.id)}
        disabled={!ok || busy}
        title={ok && !conversion(book) ? book.title : formatNote(book)}
        {...compareTicking.button(book.id)}
      >
        <span className="compare-cover">
          {image}
          <span className="compare-plus" aria-hidden="true">
            {picked.has(book.id) ? "✓" : "+"}
          </span>
        </span>
        {caption}
      </button>
    );
  };

  const owned = readers.find((r) => r.key === device?.key)?.owner;
  const firmwareOld = !!device?.firmware && !!latest && newer(latest, device.firmware);
  // what somebody has to do, before what is only good to know: a device that does not answer, one
  // whose brand or whose owner is not known, books to refresh, a firmware to install, a phone
  const asks: Ask[] = [
    ...stuck.map((name) => ({ key: `stuck-${name}`, said: t("reader.stuck", { name }) })),
    ...refused.map(({ name, why }) => ({ key: `refused-${name}`, said: t(why === "denied" ? "reader.denied" : "reader.held", { name }) })),
    ...(device?.recognised === "none" ? [{ key: "family", said: t(device.transport === "mtp" ? "reader.unknownHintMtp" : "reader.unknownHint"), act: family(device) }] : []),
    // (nobody's: said here too, where its books are looked at)
    ...(device && known?.nobodys ? [{ key: "person", said: <ReaderPerson reader={known} onChanged={onReadersChanged} /> }] : []),
    ...(device && outdated.length
      ? [
          {
            key: "outdated",
            said: count("reader.outdated", outdated.length),
            more: (
              <>
                <p className="muted small">{device.profile === "kobo" ? t("reader.outdatedHintKobo") : t("reader.outdatedHint")}</p>
                {/* (up to 300 titles: there to be opened, not read out as they come) */}
                <details className="small" aria-live="off">
                  <summary>{t("reader.seeList")}</summary>
                  <ul className="reader-outdated">
                    {outdated.slice(0, 300).map((b) => (
                      <li key={b.path}>
                        <bdi>{inLibrary?.get(b.book!)?.title ?? b.title}</bdi> <span className="muted small">— {b.outdated.map((what) => t(CHANGED_LABELS[what])).join(", ")}</span>
                      </li>
                    ))}
                  </ul>
                </details>
              </>
            ),
            act: sending?.refresh ? (
              transferBar
            ) : (
              <button
                type="button"
                className="primary"
                disabled={busy}
                onClick={() =>
                  transfer(
                    outdated.map((b) => b.book!),
                    true,
                  )
                }
              >
                {count("reader.refresh", outdated.length)}
              </button>
            ),
          },
        ]
      : []),
    ...(firmwareOld
      ? [
          {
            key: "firmware",
            said: t("reader.firmware", { version: device.firmware }),
            more: <p className="muted small">{t("reader.firmwareOld", { version: latest })}</p>,
          },
        ]
      : []),
    ...others.map((o) => ({
      key: `other-${o.key}`,
      said: t(o.fixed ? "reader.otherDisk" : "reader.other", { name: o.name }),
      act: (
        <button type="button" className="link small" onClick={() => allow(o.key, true)} disabled={busy}>
          {t("reader.useAsReader")}
        </button>
      ),
    })),
  ];

  return (
    <>
      <header className="page-head">
        <h1>{t("reader.title")}</h1>
        {devices && devices.length > 1 ? (
          <div className="chips" role="radiogroup" aria-label={t("reader.which")}>
            {devices.map((d) => (
              <button key={d.root} type="button" role="radio" className="chip" aria-checked={d.root === device?.root} onClick={() => setChosen(d.root)} disabled={busy}>
                <bdi>{d.name || d.root}</bdi>
              </button>
            ))}
          </div>
        ) : null}
      </header>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {ejected && !device ? (
        <p className="banner banner-ok" role="status">
          {t("reader.ejected")}
        </p>
      ) : null}

      <section className="panel working settings" aria-live="polite">
        {device ? (
          <>
            <div className="section-head">
              <h2>
                <span className="reader-dot reader-dot-big" style={{ background: readerColor(readers, device.key) }} aria-hidden="true" />{" "}
                <bdi>{readerLabel({ name: device.name, owner: owned }, t("reader.familyOther"))}</bdi>
              </h2>
              {ejectable(device) ? (
                <button type="button" className="secondary" onClick={eject} disabled={busy || !!reading}>
                  {ejecting ? t("reader.ejecting") : t("reader.eject")}
                </button>
              ) : null}
            </div>
            <Asks asks={asks} />
            {marked ? (
              <p className="reader-marked" role="status">
                {count("reader.markedRead", marked)}
              </p>
            ) : null}
            {/* what is good to know, all in one look */}
            <ul className="reader-facts">
              <li>{device.transport === "mtp" ? t("reader.mtp") : <span dir="ltr">{device.root}</span>}</li>
              {device.freeBytes !== null && device.totalBytes !== null ? <li>{t("reader.free", { free: fmtBytes(device.freeBytes), total: fmtBytes(device.totalBytes) })}</li> : null}
              {device.firmware && !firmwareOld ? (
                <li>
                  {t("reader.firmware", { version: device.firmware })} {latest ? t("reader.firmwareCurrent") : ""}
                </li>
              ) : null}
              {shelf && reading !== "shown" ? (
                <>
                  <li>{count("reader.holds", held.all, { mine: nf.format(held.mine) })}</li>
                  <li>
                    <button type="button" className="link small" onClick={() => readShelf(device.key, device.root)} disabled={busy || !!reading}>
                      {t("reader.reload")}
                    </button>
                  </li>
                </>
              ) : null}
              <li>
                <button type="button" className="link small" onClick={() => onOpenSettings("readers")}>
                  {t("settings.readerColors")}
                </button>
              </li>
              {/* a device used on the user's word: an MTP device not recognised, a disk of the computer */}
              {device.fixed || (device.transport === "mtp" && device.recognised !== "auto") ? (
                <li>
                  <button type="button" className="link small" onClick={() => allow(device.key, false)} disabled={busy}>
                    {t("reader.stopUsing")}
                  </button>
                </li>
              ) : null}
            </ul>
            {device.recognised === "chosen" ? (
              <div className="reader-chosen">
                {family(device)}
                <span className="muted small">{t("reader.chosenHint")}</span>
              </div>
            ) : null}
            {reading === "shown" ? (
              <div className="folder-progress" role="status">
                <span>{t("reader.reading")}</span>
                <progress />
              </div>
            ) : null}
          </>
        ) : (
          <>
            <Asks asks={asks} />
            <Beginning
              said={t("empty.reader")}
              action={{
                label: t("reader.searchAgain"),
                run: () => {
                  setSearched(true);
                  void refresh();
                },
              }}
            />
            {searched ? (
              <>
                <p className="muted">{t("reader.kinds")}</p>
                <p className="muted">{t("reader.notADisk")}</p>
              </>
            ) : null}
          </>
        )}
      </section>

      {!device && readers.length ? (
        <section className="panel working settings" aria-labelledby="t-known">
          <h2 id="t-known">{t("reader.known")}</h2>
          <p className="muted">
            {t("reader.dotsHint")}{" "}
            <button type="button" className="link" onClick={() => onOpenSettings("readers")}>
              {t("settings.readerColors")}
            </button>
          </p>
          <ul className="reader-known">
            {readers.map((r) => (
              <li key={r.key}>
                <span className="reader-dot reader-dot-big" style={{ background: readerColor(readers, r.key) }} aria-hidden="true" />
                <span>
                  <strong>
                    <bdi>{readerLabel(r)}</bdi>
                  </strong>
                  <br />
                  {/* (never plugged in: where its books are sent, and no day it was seen) */}
                  <span className="muted small">
                    {addedByHand(r) ? count("mail.knownLine", r.books.length, { address: r.address ?? "" }) : count("reader.knownLine", r.books.length, { date: fmtDate(r.seenAt) })}
                  </span>
                </span>
                <button type="button" className="link small" onClick={() => forget(r.key)}>
                  {t("reader.forget")}
                </button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {report ? (
        <div className={`banner add-result ${report.failed.length ? "banner-error" : "banner-ok"}`} role="status">
          {report.sent.length ? (
            <p>{report.refresh ? count("reader.refreshed", report.sent.length) : t("reader.sent", { count: report.sent.length, n: nf.format(report.sent.length), size: fmtBytes(report.bytes) })}</p>
          ) : null}
          {report.converted.length ? <p>{count("reader.converted", report.converted.length)}</p> : null}
          {report.drawnPages ? <p>{drawnSaid(report.drawnPages)}</p> : null}
          {report.cancelled ? <p>{t("reader.cancelled")}</p> : null}
          {/* "eject it before unplugging" only of a reader still there that can be ejected: one unplugged meanwhile is gone already */}
          {report.sent.length ? <p>{t(device?.root === report.root && ejectable(device) ? "reader.sentNote" : "reader.sentNoteMtp")}</p> : null}
          {report.failed.length ? (
            <>
              <p>{count("reader.failed", report.failed.length)}</p>
              <ul>
                {report.failed.map((f) => (
                  <li key={f.book}>
                    <bdi>{f.title}</bdi> — {errorMessage(f)}
                  </li>
                ))}
              </ul>
            </>
          ) : null}
          {report.noFormat.length ? (
            <>
              <p>{count("reader.noFormatList", report.noFormat.length)}</p>
              <ul>
                {report.noFormat.map((f) => (
                  <li key={f.book}>
                    <bdi>{f.title}</bdi> ({f.detail})
                  </li>
                ))}
              </ul>
            </>
          ) : null}
        </div>
      ) : null}

      {device && shelf && reading !== "shown" ? (
        <ReaderBooks
          root={device.root}
          readerName={readerLabel({ name: device.name, owner: readers.find((r) => r.key === device.key)?.owner }, t("reader.title"))}
          books={shelf.books}
          writable={shelf.writable !== false}
          busy={busy || !!reading}
          onAdded={(books) => {
            if (books.length) onBooksAdded(books);
            // (the books added are the library's now: the reader is read again, out of sight)
            void readShelf(device.key, device.root, true);
          }}
          onRemoved={(paths) => {
            const gone = new Set(paths);
            setShelf((current) => (current ? { ...current, books: current.books.filter((b) => !gone.has(b.path)) } : current));
            void refresh();
            onReadersChanged();
          }}
        />
      ) : null}

      {device ? (
        <section className="panel working reader-pick" aria-labelledby="t-pick">
          <div className="section-head">
            <h2 id="t-pick">{focus ? t("reader.compareTitle") : t("reader.pick")}</h2>
            {focus ? null : (
              <div className="chips" role="radiogroup" aria-label={t("sort.filterLabel")}>
                <button type="button" role="radio" className="chip" aria-checked={!showAll} onClick={() => setShowAll(false)}>
                  {t("reader.filterMissing")}
                </button>
                <button type="button" role="radio" className="chip" aria-checked={showAll} onClick={() => setShowAll(true)}>
                  {t("reader.filterAll")}
                </button>
              </div>
            )}
          </div>
          <p className="muted small">{t("reader.compareHint")}</p>
          <label className="search reader-search">
            <span className="sr-only">{t("search.label")}</span>
            <input type="search" spellCheck={false} dir="auto" list="reader-names" placeholder={t("reader.comparePlaceholder")} value={query} onChange={(e) => setQuery(e.currentTarget.value)} />
            <datalist id="reader-names">
              {(names.typed === typed ? names.authors : []).map((a) => (
                <option key={`a-${a}`} value={a} />
              ))}
              {(names.typed === typed ? names.series : []).map((s) => (
                <option key={`s-${s}`} value={s} />
              ))}
            </datalist>
          </label>

          {focus ? (
            <>
              <div className="folder-actions">
                <button
                  type="button"
                  className="link small"
                  onClick={() => setPicked((current) => new Set([...current, ...compared.filter((b) => !onReader.has(b.id) && readable(b)).map((b) => b.id)]))}
                >
                  {t("reader.selectShown")}
                </button>
                <button type="button" className="link small" onClick={() => setPicked(new Set())} disabled={picked.size === 0}>
                  {t("reader.clear")}
                </button>
              </div>
              <div className="compare">
                <div className="compare-side">
                  <h3>
                    {t("reader.mine")} <span className="muted">· {nf.format(compared.length)}</span>
                  </h3>
                  <div className="compare-grid">{compared.map((b) => tile(b, "library"))}</div>
                </div>
                <div className="compare-side">
                  <h3>
                    <bdi>{readerLabel({ name: device.name, owner: readers.find((r) => r.key === device.key)?.owner }, t("reader.title"))}</bdi>{" "}
                    <span className="muted">· {nf.format(compared.filter((b) => onReader.has(b.id)).length)}</span>
                  </h3>
                  <div className="compare-grid" {...{ [BOXES]: "" }}>
                    {compared.map((b) => tile(b, "reader"))}
                  </div>
                </div>
              </div>
              {strangers.length ? (
                <>
                  <p className="muted">{count("reader.notInLibrary", strangers.length)}</p>
                  <ul className="reader-outdated">
                    {strangers.map((b) => (
                      <li key={b.path}>
                        <bdi>{b.title}</bdi>{" "}
                        <button type="button" className="link small" onClick={() => removeFromReader(b)} disabled={busy}>
                          {t("reader.remove")}
                        </button>
                      </li>
                    ))}
                  </ul>
                </>
              ) : null}
            </>
          ) : (
            <>
              <div className="folder-actions">
                <button type="button" className="link small" onClick={() => setPicked((current) => new Set([...current, ...matching.filter(readableId)]))}>
                  {t("reader.selectShown")}
                </button>
                <button type="button" className="link small" onClick={() => setPicked(new Set())} disabled={picked.size === 0}>
                  {t("reader.clear")}
                </button>
              </div>
              <div className="chips" role="group" aria-label={t("library.sortBy")}>
                {LIST_ORDERS.map(([key, label]) => (
                  <button key={key} type="button" className="chip" aria-pressed={order === key} onClick={() => setOrder(key)}>
                    {t(label)}
                  </button>
                ))}
              </div>
              {found?.key === foundKey && matching.length === 0 ? <p className="muted">{t("reader.nothing")}</p> : null}
              <ul className="reader-list" {...{ [BOXES]: "" }}>
                {shown.map((book) => {
                  const ok = readable(book);
                  const thumb = lib ? thumbUrl(lib, book) : null;
                  return (
                    <li key={book.id}>
                      <label className={ok ? "reader-row" : "reader-row reader-row-off"}>
                        <input type="checkbox" checked={picked.has(book.id)} disabled={!ok || busy} {...listTicking.checkbox(book.id)} />
                        {thumb ? <img src={thumb} alt="" loading="lazy" /> : <span className="queue-noimg" aria-hidden="true" />}
                        <span className="queue-text">
                          <span className="ellipsis queue-title" dir="auto">
                            {book.title}
                          </span>
                          <span className="ellipsis muted small">{formatNote(book)}</span>
                        </span>
                        {onReader.has(book.id) ? <span className="pill pill-ok">{t("reader.onReader")}</span> : null}
                      </label>
                    </li>
                  );
                })}
                {shown.length < matching.length ? <li ref={listEnd} className="reader-more" aria-hidden="true" /> : null}
              </ul>
            </>
          )}
          {sending && !sending.refresh ? transferBar : null}
          <div className="reader-actions">
            <span className="small muted">{t("reader.replaceNote")}</span>
            <div>
              <button type="button" className="primary" onClick={() => transfer([...picked], false)} disabled={busy || picked.size === 0}>
                {count("reader.send", picked.size)}
              </button>
            </div>
          </div>
        </section>
      ) : null}
    </>
  );
}
