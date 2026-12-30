// What an e-reader holds, seen (session 65 of the audit, the maintainer's first point of
// 2026-12-19): every book on it as the Library's table shows its books (`BookTable`, the same
// table), in the order chosen, only the rows in sight drawn; all of them or only those the library
// does not have; several chosen as everywhere else (Ctrl, Shift and a click, the keyboard); then
// added to the library (copied: the reader keeps them) or removed from the reader, which is asked
// first, with how many and how many the library does not have. Nothing is removed before the answer.
import { useCallback, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { AddReport, Book } from "../types";
import { errorMessage, fmtBytes } from "../library";
import { heldLines } from "../lines";
import { useMoreAcross } from "../narrow";
import { NOTHING, allOf, toggled, type Selection } from "../selection";
import { seriesText } from "../sorting";
import type { ColumnSet, TableSort } from "../table";
import { READER_COLUMNS } from "../windowSettings";
import { confirmFirst } from "../dialogs";
import { readerRows, removeQuestion, sortedRows, type ReaderBook, type ReaderColumn, type ReaderRow } from "../readers";
import { OWN_NUMBERS } from "../bookList";
import { BookTable, type TableLook } from "./BookTable";

const READER_TABLE: ColumnSet<ReaderColumn> = {
  all: READER_COLUMNS,
  room: { title: 200, authors: 120, series: 100, format: 80, size: 88, library: 120 },
  // (whether the library has the book never leaves: it is what the page is for)
  leaving: ["format", "size", "series"],
  floors: { title: 200, authors: 120 },
  kept: { columns: "readerColumns", widths: "readerWidths" },
};

export const READER_LOOK: TableLook<ReaderRow, ReaderColumn> = {
  set: READER_TABLE,
  labels: { title: "sort.fields.title", authors: "sort.fields.authors", series: "sort.fields.series", format: "readerBooks.format", size: "readerBooks.size", library: "readerBooks.inLibrary" },
  widths: { title: "minmax(200px, 3fr)", authors: "minmax(120px, 1.5fr)", series: "minmax(0, 1.6fr)", format: "6rem", size: "6.5rem", library: "minmax(7.5rem, 0.8fr)" },
  shares: { title: 330, authors: 190, series: 200, format: 96, size: 104, library: 136 },
  numeric: ["size"],
  cell: (row, column, { t }) => {
    switch (column) {
      case "title":
        return row.title;
      case "authors":
        return row.authors.join(", ");
      case "series":
        return seriesText(t, row.series, row.seriesIndex);
      case "format":
        return row.format;
      case "size":
        return row.size === null ? "" : fmtBytes(row.size);
      case "library":
        return row.mine ? <span className="muted">{t("readerBooks.yes")}</span> : <span className="reader-stranger">{t("readerBooks.no")}</span>;
    }
  },
};

/** What adding books from a reader answers (`device_add_books`). */
interface Added {
  report: AddReport;
  missing: { path: string; code: string; detail: string }[];
}

/** What removing books from a reader answers (`device_remove_books`). */
interface Removed {
  removed: string[];
  failed: { path: string; code: string; detail: string }[];
}

interface Props {
  /** Where the reader is (`device.root`) and what it is called, for the question. */
  root: string;
  readerName: string;
  books: readonly ReaderBook[];
  /** The reader takes files: books can be removed from it. */
  writable: boolean;
  /** Something else is being done with the reader (a sending, ejecting). */
  busy: boolean;
  /** Books were added to the library: they join the library shown, and the reader is read again. */
  onAdded: (books: Book[]) => void;
  /** Books left the reader (their paths). */
  onRemoved: (paths: string[]) => void;
}

export function ReaderBooks({ root, readerName, books, writable, busy, onAdded, onRemoved }: Props) {
  const { t, i18n } = useTranslation();
  // the table scrolls in its own box, as the list of books to send does: the page goes on below it
  const scroller = useRef<HTMLDivElement>(null);
  useMoreAcross(scroller);
  const [onlyStrangers, setOnlyStrangers] = useState(false);
  const [sort, setSort] = useState<TableSort<ReaderColumn>>({ column: "authors", descending: false });
  const [selection, setSelection] = useState<Selection>(NOTHING);
  const [working, setWorking] = useState<"adding" | "removing" | null>(null);
  const [said, setSaid] = useState<{ ok: boolean; lines: string[] } | null>(null);

  // each file keeps its number while the page is open: a book removed or added does not change the others'
  const [numbers] = useState(() => new Map<string, number>());
  const numberOf = useCallback(
    (path: string) => {
      let n = numbers.get(path);
      if (n === undefined) {
        // (from 1: a number 0 is taken for none where the rows are read back)
        n = numbers.size + 1;
        numbers.set(path, n);
      }
      return n;
    },
    [numbers],
  );
  const rows = useMemo(() => readerRows(books, numberOf), [books, numberOf]);
  const strangers = useMemo(() => rows.filter((r) => !r.mine).length, [rows]);
  const shown = useMemo(() => sortedRows(onlyStrangers ? rows.filter((r) => !r.mine) : rows, sort.column, sort.descending, i18n.language), [rows, onlyStrangers, sort, i18n.language]);
  const ids = useMemo(() => shown.map((r) => r.id), [shown]);
  const lines = useMemo(() => heldLines(shown), [shown]);
  // what is chosen among the rows shown (a row filtered out or gone is no longer chosen)
  const chosenRows = useMemo(() => shown.filter((r) => selection.ids.has(r.id)), [shown, selection]);
  const chosen = useMemo<Selection>(() => (chosenRows.length === selection.ids.size ? selection : { ids: new Set(chosenRows.map((r) => r.id)), anchor: selection.anchor }), [chosenRows, selection]);
  const toAdd = chosenRows.filter((r) => !r.mine);

  const nf = new Intl.NumberFormat(i18n.language);
  const count = (key: string, n: number, more?: Record<string, unknown>) => t(key, { count: n, n: nf.format(n), ...more });
  const stopped = busy || working !== null;

  /** Copies the books chosen that the library does not have into it; the reader keeps them. */
  const add = async () => {
    const paths = toAdd.map((r) => r.path);
    if (!paths.length) return;
    setSaid(null);
    setWorking("adding");
    try {
      const answer = await invoke<Added>("device_add_books", { root, paths });
      const { report, missing } = answer;
      const n = report.added.length;
      const lines = [n ? count("add.done", n) : t("add.none")];
      if (report.duplicates.length)
        lines.push(count("add.duplicates", report.duplicates.length), ...report.duplicates.map((d) => t("add.duplicateOf", { file: d.file.split(/[\\/]/).pop(), title: d.detail })));
      const failed = [...report.failed.map((f) => `${f.file.split(/[\\/]/).pop()} — ${f.detail}`), ...missing.map((m) => `${m.path} — ${errorMessage(m)}`)];
      if (failed.length) lines.push(count("add.failed", failed.length), ...failed);
      setSaid({ ok: failed.length === 0, lines });
      setSelection(NOTHING);
      onAdded(report.books);
    } catch (e) {
      setSaid({ ok: false, lines: [errorMessage(e)] });
    } finally {
      setWorking(null);
    }
  };

  /** Removes the books chosen from the reader, once the user has answered the question. */
  const remove = async () => {
    const leaving = chosenRows;
    if (!leaving.length || !writable) return;
    const question = removeQuestion(leaving)
      .map((part) => t(part.key, { count: part.count, n: nf.format(part.count), reader: readerName }))
      .join("\n\n");
    if (!(await confirmFirst(question, { yes: t("readerBooks.removeYes"), no: t("book.cancel"), danger: true }))) return;
    setSaid(null);
    setWorking("removing");
    try {
      const answer = await invoke<Removed>("device_remove_books", { root, paths: leaving.map((r) => r.path) });
      const lines = [count("readerBooks.removed", answer.removed.length)];
      if (answer.failed.length) lines.push(count("readerBooks.notRemoved", answer.failed.length), ...answer.failed.map((f) => `${f.path} — ${errorMessage(f)}`));
      setSaid({ ok: answer.failed.length === 0, lines });
      setSelection(NOTHING);
      if (answer.removed.length) onRemoved(answer.removed);
    } catch (e) {
      setSaid({ ok: false, lines: [errorMessage(e)] });
    } finally {
      setWorking(null);
    }
  };

  return (
    <section className="panel working reader-books" aria-labelledby="t-reader-books">
      <div className="section-head">
        <h2 id="t-reader-books">{t("readerBooks.title")}</h2>
        <div className="chips" role="radiogroup" aria-label={t("sort.filterLabel")}>
          <button type="button" role="radio" className="chip" aria-checked={!onlyStrangers} onClick={() => setOnlyStrangers(false)}>
            {t("readerBooks.all")} <span className="muted">{nf.format(rows.length)}</span>
          </button>
          <button type="button" role="radio" className="chip" aria-checked={onlyStrangers} onClick={() => setOnlyStrangers(true)}>
            {t("readerBooks.strangers")} <span className="muted">{nf.format(strangers)}</span>
          </button>
        </div>
      </div>
      {said ? (
        <div className={`banner add-result ${said.ok ? "banner-ok" : "banner-error"}`} role="status">
          {said.lines.map((line, i) => (
            <p key={i}>
              <bdi>{line}</bdi>
            </p>
          ))}
        </div>
      ) : null}
      {shown.length === 0 ? (
        <p className="muted">{onlyStrangers ? t("readerBooks.noStranger") : t("readerBooks.empty")}</p>
      ) : (
        <div className="reader-books-scroll" ref={scroller} {...OWN_NUMBERS}>
          <BookTable<ReaderRow, ReaderColumn>
            ids={ids}
            lines={lines}
            scrollRef={scroller}
            sort={sort}
            onSort={setSort}
            look={READER_LOOK}
            // a row clicked alone is chosen, or no longer (there is no page to open for a book of the reader)
            onOpen={(row) => setSelection((now) => toggled(now, row.id))}
            selection={chosen}
            onSelection={setSelection}
          />
        </div>
      )}
      <div className="reader-actions">
        <div className="folder-actions">
          <button type="button" className="link small" onClick={() => setSelection(allOf(ids))} disabled={!ids.length}>
            {t("reader.selectShown")}
          </button>
          <button type="button" className="link small" onClick={() => setSelection(NOTHING)} disabled={chosenRows.length === 0}>
            {t("reader.clear")}
          </button>
        </div>
        <div className="reader-books-gestures">
          <button type="button" className="secondary" onClick={add} disabled={stopped || toAdd.length === 0}>
            {working === "adding" ? t("readerBooks.adding") : toAdd.length ? count("readerBooks.add", toAdd.length) : t("readerBooks.addNone")}
          </button>
          {writable ? (
            <button type="button" className="secondary danger" onClick={remove} disabled={stopped || chosenRows.length === 0}>
              {working === "removing" ? t("readerBooks.removing") : chosenRows.length ? count("readerBooks.remove", chosenRows.length) : t("readerBooks.removeNone")}
            </button>
          ) : null}
        </div>
      </div>
      {writable ? null : (
        <p className="muted small" role="note">
          {t("readerBooks.readOnly")}
        </p>
      )}
    </section>
  );
}
