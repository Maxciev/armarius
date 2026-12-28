import { useCallback, useEffect, useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import type { CalibreColumn, ColumnsBrought, LibraryChanged } from "../types";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { tellFields, useFields, useFieldsKnown } from "../ownFields";
import { onTurned, sayDone, sayWhat } from "../undo";
import { doing, over } from "../underWay";

/** The columns that can be brought in as fields, and are not yet. */
export const offeredOf = (columns: readonly CalibreColumn[] | null | undefined) => (columns ?? []).filter((c) => c.as && !c.field);
/** Those proposed: every one a book has something in. */
export const proposedOf = (columns: readonly CalibreColumn[] | null | undefined): ReadonlySet<string> => new Set(offeredOf(columns).flatMap((c) => (c.books === 0 ? [] : [c.label])));

/**
 * Coming from calibre, said (session 63 of the audit): one sentence naming the custom columns of
 * calibre's that cannot be taken in, and saying they stay, untouched, in calibre's own file. In the
 * plan of the first opening and in Settings › My library; nothing when there is none.
 */
export function CalibreColumnsSaid({ columns }: { columns: readonly CalibreColumn[] | null | undefined }) {
  const { t, i18n } = useTranslation();
  const left = (columns ?? []).filter((c) => !c.as);
  if (!left.length) return null;
  const names = new Intl.ListFormat(i18n.language, { type: "conjunction" }).format(left.map((c) => t("welcome.calibreColumnName", { name: c.name })));
  return <p className="calibre-columns">{t("welcome.calibreColumns", { count: left.length, names })}</p>;
}

/** The columns that can be brought in, each with its box, what it becomes and how many books have something in it. */
export function CalibreColumnsChoice({
  columns,
  chosen,
  onChoose,
  disabled = false,
  labelledBy,
}: {
  columns: readonly CalibreColumn[] | null | undefined;
  chosen: ReadonlySet<string>;
  onChoose: (chosen: ReadonlySet<string>) => void;
  disabled?: boolean;
  labelledBy: string;
}) {
  const { t } = useTranslation();
  const toggle = (label: string) => {
    const now = new Set(chosen);
    if (!now.delete(label)) now.add(label);
    onChoose(now);
  };
  return (
    <ul className="rename-examples readings-list" aria-labelledby={labelledBy}>
      {offeredOf(columns).map((c) => (
        <li key={c.label}>
          <label className="check">
            <input type="checkbox" checked={chosen.has(c.label)} disabled={disabled} onChange={() => toggle(c.label)} /> <bdi>{c.name}</bdi>{" "}
            <span className="muted">
              {t(`fields.kinds.${c.kind === "rating" ? "stars" : c.as}`)}
              {c.books === null ? "" : ` · ${t("count.books", { count: c.books })}`}
            </span>
          </label>
        </li>
      ))}
    </ul>
  );
}

/**
 * Settings › My library, for as long as calibre's database is in the library's folder: its columns
 * brought in as fields, those the user ticks (one gesture, which Ctrl+Z takes back), and the
 * sentence that names those that cannot be.
 */
export function CalibreColumnsKept({ folder, onChanged }: { folder: string; onChanged: (changed: LibraryChanged) => void }) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const [columns, setColumns] = useState<CalibreColumn[] | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const known = useFieldsKnown();
  const fields = useFields();
  const show = useCallback((said: CalibreColumn[] | null) => {
    setColumns(said);
    setChosen(proposedOf(said));
  }, []);
  // (asked again when a field comes from calibre or goes: a column removed as a field, or taken back by Ctrl+Z, can be brought again)
  const brought = fields.map((field) => field.calibre ?? "").join();
  useEffect(() => {
    let current = true;
    const ask = () =>
      invoke<CalibreColumn[] | null>("calibre_columns").then(
        (said) => current && show(said),
        // (a sentence that cannot be said is not a fault: the library is read as it is)
        () => current && show(null),
      );
    void ask();
    const stop = onTurned(() => void ask());
    return () => {
      current = false;
      stop();
    };
  }, [folder, brought, show]);

  const bring = async () => {
    setBusy(true);
    setError(null);
    const kind = "editing" as const;
    const stop = { run: () => invoke("cancel_books_to_each"), failed: "editMany.notStopped" };
    let total = 0;
    const unlisten = await listen<[number, number]>("books-each", (e) => {
      total = e.payload[1];
      doing({ kind, done: e.payload[0], total }, stop);
    });
    try {
      const labels = offeredOf(columns).flatMap((c) => (chosen.has(c.label) ? [c.label] : []));
      const done = await invoke<ColumnsBrought>("calibre_columns_bring", { labels });
      tellFields(done.fields);
      onChanged({ books: done.changed, gone: [], whole: false });
      await sayDone(sayWhat({ kind: "columnsBrought", count: done.books, name: "" }));
      if (done.stopped) say(t("selection.stopped", { done: done.books + done.failed, total }));
      if (done.cut) say(t("fields.cut", { n: new Intl.NumberFormat(i18n.language).format(done.cut) }));
      if (done.failed) sayFailed(t("fields.notBrought", { books: t("count.books", { count: done.failed }) }));
    } catch (e) {
      setError(e);
    } finally {
      unlisten();
      over(kind);
      setBusy(false);
    }
  };

  // (fields that cannot be asked cannot be made either)
  if (!known || !offeredOf(columns).length) return <CalibreColumnsSaid columns={known ? columns : columns?.map((c) => (c.field ? c : { ...c, as: null }))} />;
  return (
    <section className="found" aria-labelledby={`${id}-t`}>
      <h3 id={`${id}-t`}>{t("fields.calibreTitle")}</h3>
      <p className="muted">{t("fields.calibreHint")}</p>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      <CalibreColumnsChoice columns={columns} chosen={chosen} onChoose={setChosen} disabled={busy} labelledBy={`${id}-t`} />
      <div className="folder-actions">
        <button type="button" className="secondary" onClick={() => void bring()} disabled={busy || !chosen.size}>
          {t("fields.bring")}
        </button>
      </div>
      <CalibreColumnsSaid columns={columns} />
    </section>
  );
}
