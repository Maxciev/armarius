import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import { say } from "../messages";
import { mergeBooks } from "../merge";
import { invoke } from "@tauri-apps/api/core";
import type { Book, DuplicateGroup, DuplicateTwin, LibraryView } from "../types";
import { errorMessage, fmtBytes, thumbUrl } from "../library";
import { seriesText } from "../sorting";
import { readableFormat } from "../reading";
import { CoverViewer, type ViewCover } from "./CoverViewer";
import { newBooks, useLibraryEvents, type LibraryEvents } from "../libraryEvents";

interface Props {
  lib: LibraryView;
  /** What changed in the library: looked for again when books come or go. */
  events: LibraryEvents;
  /** A book left the library, or received formats: show the library as it is now. */
  onLibraryChanged: () => void;
  /** Opens a book in Armarius's reader: the surest way to tell two books apart. */
  onRead: (book: Book) => void;
  /** The cases found: the page says how many in its first lines. */
  onFound?: (cases: DuplicateGroup[]) => void;
  /** Changed when the texts of the books were compared, or two books set apart: looked for again. */
  compared?: number;
}

const REASONS: Record<string, string> = { sameFile: "dup.reasonSameFile", sameTitleAuthor: "dup.reasonSameTitleAuthor", sameIsbn: "dup.reasonSameIsbn", sameText: "dup.reasonSameText" };
const CAUTIONS: Record<string, string> = { titlesDiffer: "dup.cautionTitlesDiffer", textTitlesDiffer: "dup.cautionTextTitlesDiffer", seriesDiffer: "dup.cautionSeriesDiffer" };
const WHYS: Record<string, string> = { organized: "dup.whyOrganized", read: "dup.whyRead", formats: "dup.whyFormats", cover: "dup.whyCover", summary: "dup.whySummary" };

const keyOf = (group: DuplicateGroup) => group.books.map((twin) => twin.book.id).join("-");

/**
 * "Duplicates", inside "To organize": the books the library holds twice, side by side. The user
 * makes them one (the book chosen receives the others' formats and, field by field, what is
 * chosen in the comparison; the others' folders go to the recycle bin) or says they are not the
 * same book. Nothing is removed without the user's word.
 */
export function Duplicates({ lib, events, onLibraryChanged, onRead, onFound, compared }: Props) {
  const { t, i18n } = useTranslation();
  const [groups, setGroups] = useState<DuplicateGroup[] | null>(null);
  // case → the book the user chose to keep, when it is not the one proposed
  const [picked, setPicked] = useState<Record<string, number>>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [viewing, setViewing] = useState<{ group: string; start: string } | null>(null);
  const nf = new Intl.NumberFormat(i18n.language);

  // (the page gives a new `onFound` at each drawing, which does the same)
  const told = useLatest(onFound);
  const load = useCallback(async () => {
    try {
      const found = (await invoke<DuplicateGroup[] | null>("duplicates_find")) ?? [];
      setGroups(found);
      told.current?.(found);
    } catch (e) {
      setError(e);
      setGroups([]);
      told.current?.([]);
    }
  }, [told]);
  // (looked for again when the library is read again, and when books come or go)
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- looked for again when the library changes
    load();
  }, [load, lib.importedAt, compared]);
  useLibraryEvents(events, (event) => {
    if (newBooks(event)) void load();
  });

  const act = async (action: () => Promise<string | null>) => {
    setBusy(true);
    setError(null);
    try {
      const done = await action();
      if (done) say(done);
    } catch (e) {
      setError(e);
    } finally {
      await load();
      setBusy(false);
    }
  };

  // (the comparison, field by field, is the dialog of books made one: `merge.ts`)
  const keep = (group: DuplicateGroup) => {
    const id = picked[keyOf(group)] ?? group.keep;
    const kept = group.books.find((twin) => twin.book.id === id);
    if (!kept) return;
    mergeBooks(
      kept.book,
      group.books.filter((twin) => twin.book.id !== id).map((twin) => twin.book),
      () => {
        onLibraryChanged();
        void load();
      },
    );
  };

  const apart = (group: DuplicateGroup) =>
    act(async () => {
      await invoke("duplicates_apart", { ids: group.books.map((twin) => twin.book.id) });
      return null;
    });

  const addedOn = (twin: DuplicateTwin) => {
    const added = twin.book.added ? new Date(twin.book.added.replace(" ", "T")) : null;
    return added && !Number.isNaN(added.getTime()) ? new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium" }).format(added) : "";
  };

  const shown = viewing ? groups?.find((group) => keyOf(group) === viewing.group) : undefined;
  const viewCovers: ViewCover[] = (shown?.books ?? [])
    .filter((twin) => twin.book.hasCover)
    .map((twin) => ({
      key: String(twin.book.id),
      label: twin.book.title,
      w: twin.cover?.w,
      h: twin.cover?.h,
      thumb: thumbUrl(lib, twin.book),
      full: () => invoke<ArrayBuffer>("book_cover", { id: twin.book.id }),
    }));

  // none found: nothing is shown (what is at nought is not, on "To organize")
  if (!error && !groups?.length) return null;
  return (
    <section className="panel working" aria-labelledby="t-duplicates">
      <div className="section-head">
        <h2 id="t-duplicates" tabIndex={-1}>
          {t("nav.duplicates")}
        </h2>
        {groups?.length ? <span className="muted small">{t("dup.count", { count: groups.length, n: nf.format(groups.length) })}</span> : null}
      </div>
      <p className="muted">{t("dup.intro")}</p>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {groups?.map((group) => {
        const key = keyOf(group);
        const chosen = picked[key] ?? group.keep;
        return (
          <div key={key} className="dup-group">
            <p className="dup-why">
              <strong>{group.reasons.map((reason) => t(REASONS[reason] ?? reason)).join(" · ")}</strong>
            </p>
            {group.cautions.map((caution) => (
              <p key={caution} className="dup-caution">
                {t(CAUTIONS[caution] ?? caution)}
              </p>
            ))}
            <div className="dup-books" role="radiogroup" aria-label={t("dup.keep")}>
              {group.books.map((twin) => {
                const b = twin.book;
                const thumb = thumbUrl(lib, b);
                const date = addedOn(twin);
                return (
                  <div key={b.id} className="dup-book" data-chosen={chosen === b.id || undefined}>
                    {thumb ? (
                      <button type="button" className="cover-zoom" onClick={() => setViewing({ group: key, start: String(b.id) })} aria-label={t("cover.view")} title={t("cover.view")}>
                        <img src={thumb} alt="" loading="lazy" />
                      </button>
                    ) : (
                      <span className="book-nocover" aria-hidden="true" />
                    )}
                    <div className="dup-facts">
                      <strong>
                        <bdi>{b.title}</bdi>
                      </strong>
                      <span className="small">
                        <bdi>{b.authors.join(", ")}</bdi>
                        {b.series ? (
                          <>
                            {" · "}
                            <bdi>{seriesText(t, b.series, b.seriesIndex)}</bdi>
                          </>
                        ) : null}
                      </span>
                      <span className="muted small">
                        {[
                          ...twin.files.map((file) => `${file.format} · ${fmtBytes(file.size)}`),
                          twin.cover ? `${t("sort.cover")} ${nf.format(twin.cover.w)} × ${nf.format(twin.cover.h)} px` : "",
                          twin.isbn ? `ISBN ${twin.isbn}` : "",
                          date ? t("dup.added", { date }) : "",
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </span>
                      {b.organized || b.read ? (
                        <span className="dup-badges">
                          {b.organized ? <span className="badge-ok">{t("dup.badgeOrganized")}</span> : null}
                          {b.read ? <span className="badge-ok">{t("dup.badgeRead")}</span> : null}
                        </span>
                      ) : null}
                      <span className="dup-choice">
                        <label className="dup-keep">
                          <input type="radio" name={`keep-${key}`} checked={chosen === b.id} onChange={() => setPicked((all) => ({ ...all, [key]: b.id }))} disabled={busy} />
                          {t("dup.keepThis")}
                        </label>
                        <button
                          type="button"
                          className="link small dup-read"
                          onClick={() => onRead(b)}
                          disabled={!readableFormat(b)}
                          title={readableFormat(b) ? undefined : t("reading.cannot", { formats: b.formats.join(", ") })}
                        >
                          {t("reading.read")}
                        </button>
                      </span>
                      {b.id === group.keep ? (
                        <span className="muted small">{group.keepWhy.length ? t("dup.proposed", { why: group.keepWhy.map((why) => t(WHYS[why] ?? why)).join(", ") }) : t("dup.proposedOldest")}</span>
                      ) : null}
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="dup-actions">
              <p className="muted small">{t("dup.keepNote")}</p>
              <button type="button" className="secondary" onClick={() => apart(group)} disabled={busy}>
                {t("dup.apart")}
              </button>
              <button type="button" className="primary" onClick={() => keep(group)} disabled={busy}>
                {t("dup.merge")}
              </button>
            </div>
          </div>
        );
      })}
      {viewing && viewCovers.length ? <CoverViewer covers={viewCovers} start={viewing.start} onClose={() => setViewing(null)} /> : null}
    </section>
  );
}
