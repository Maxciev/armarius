import { useEffect, useId, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import type { BookActions } from "../bookActions";
import type { LibraryView, MergeComparison, MergePicks, MergeSide } from "../types";
import { closeMerge, type Merging } from "../merge";
import { errorMessage, thumbUrl } from "../library";
import { AcrossBox } from "./AcrossBox";
import { FIELD_LABELS, Value } from "./FolderFound";
import { Dialog } from "./Dialog";

const SIDES: MergeSide[] = ["keep", "other"];

/** One book beside the one kept: its fields that differ, each with the side it is taken from. */
function Compared({ lib, compared, picks, setPicks }: { lib: LibraryView | null; compared: MergeComparison; picks: MergePicks; setPicks: (picks: MergePicks) => void }) {
  const { t } = useTranslation();
  const id = useId();
  const label = (name: string) => (FIELD_LABELS[name] ? t(FIELD_LABELS[name]) : name);
  const side = (name: string, proposed: MergeSide) => picks.fields[name] ?? proposed;
  const cover = picks.cover ?? compared.coverProposed;
  const book = (which: MergeSide) => (which === "keep" ? compared.keep : compared.other);
  return (
    <>
      <AcrossBox className="found-table-wrap">
        <table className="found-table merge-table">
          <caption className="sr-only">{t("merge.caption", { title: compared.other.title })}</caption>
          <thead>
            <tr>
              <th scope="col">{t("found.field")}</th>
              {SIDES.map((which) => (
                <th key={which} scope="col">
                  {t(which === "keep" ? "merge.kept" : "merge.other")}
                  <span className="muted found-when">
                    <bdi>{book(which).formats.join(", ")}</bdi>
                  </span>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {compared.covers ? (
              <tr>
                <th scope="row">{t("found.fieldCover")}</th>
                {SIDES.map((which) => {
                  const thumb = lib ? thumbUrl(lib, book(which)) : null;
                  return (
                    <td key={which}>
                      <label className="merge-pick">
                        <input type="radio" name={`${id}-cover`} checked={cover === which} onChange={() => setPicks({ ...picks, cover: which })} />
                        {thumb ? <img className="merge-cover" src={thumb} alt="" /> : <span className="book-nocover" aria-hidden="true" />}
                      </label>
                    </td>
                  );
                })}
              </tr>
            ) : null}
            {compared.fields.map((f) => (
              <tr key={f.name}>
                <th scope="row">{label(f.name)}</th>
                {SIDES.map((which) => (
                  <td key={which}>
                    <label className="merge-pick">
                      <input type="radio" name={`${id}-${f.name}`} checked={side(f.name, f.proposed) === which} onChange={() => setPicks({ ...picks, fields: { ...picks.fields, [f.name]: which } })} />
                      <Value name={f.name} value={which === "keep" ? f.keep : f.other} />
                    </label>
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </AcrossBox>
      <p className="muted small">{[compared.same ? t("found.same") : "", compared.formats.length ? t("merge.formats", { formats: compared.formats.join(", ") }) : ""].filter(Boolean).join(" ")}</p>
    </>
  );
}

/** The dialog itself, a file of its own: loaded when it is first opened (see `MergeBooks.tsx`). */
export default function MergeDialog({ lib, merging, actions }: { lib: LibraryView | null; merging: Merging; actions: BookActions }) {
  const { t } = useTranslation();
  const root = useRef<HTMLFormElement>(null);
  const [compared, setCompared] = useState<MergeComparison[] | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [picks, setPicks] = useState<Record<number, MergePicks>>({});
  const { keep, others, done } = merging;

  useEffect(() => {
    let live = true;
    Promise.all(others.map((other) => invoke<MergeComparison>("books_compare", { keep: keep.id, other: other.id })))
      .then((all) => live && setCompared(all))
      .catch((e) => live && setError(e));
    return () => {
      live = false;
    };
  }, [keep.id, others]);

  useEffect(() => {
    if (compared) root.current?.querySelector<HTMLElement>("button[type=submit]")?.focus();
  }, [compared]);

  const apply = () => {
    if (!compared) return;
    closeMerge();
    void actions.merge(
      keep,
      compared.map((c) => ({ book: c.other, picks: picks[c.other.id] ?? { fields: {}, cover: null } })),
      done,
    );
  };

  return (
    <Dialog
      as="form"
      className="panel merge-books"
      labelledBy="merge-books-title"
      boxRef={root}
      onClose={closeMerge}
      onSubmit={(e) => {
        e.preventDefault();
        apply();
      }}
    >
      <h2 id="merge-books-title">{t("merge.title", { title: keep.title })}</h2>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {compared?.map((c) => (
        <Compared key={c.other.id} lib={lib} compared={c} picks={picks[c.other.id] ?? { fields: {}, cover: null }} setPicks={(p) => setPicks((all) => ({ ...all, [c.other.id]: p }))} />
      ))}
      <div className="book-form-actions">
        <button type="button" className="secondary" onClick={closeMerge}>
          {t("book.cancel")}
        </button>
        <button type="submit" className="primary" disabled={!compared}>
          {t("merge.apply")}
        </button>
      </div>
    </Dialog>
  );
}
