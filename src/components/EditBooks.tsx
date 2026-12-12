import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import type { Book } from "../types";
import type { BookActions } from "../bookActions";
import { LANGUAGE_CODES, languageName } from "../sorting";
import { NO_CHANGE, closeEditBooks, fieldsOf, shared, tagCounts, unchanged, useEditing, type Change } from "../editBooks";

/** Splits authors typed on one line: "A & B". */
const authorsOf = (text: string) =>
  text
    .split("&")
    .map((a) => a.trim())
    .filter(Boolean);

/** The dialog of the books chosen (see `editBooks.ts`), drawn once by `App.tsx`; open while books are given to it. */
export function EditBooks({ actions }: { actions: BookActions }) {
  const books = useEditing();
  // (a window closed closes it: it is not found open by the next)
  useEffect(() => closeEditBooks, []);
  return books ? <EditDialog key={books.map((b) => b.id).join(",")} books={books} actions={actions} /> : null;
}

/** "Unchanged" (the select's value while the language is left alone). */
const ALONE = "*";

function EditDialog({ books, actions }: { books: readonly Book[]; actions: BookActions }) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  const root = useRef<HTMLFormElement>(null);
  const [removed, setRemoved] = useState<string[]>([]);
  const [added, setAdded] = useState<string[]>([]);
  const [newTag, setNewTag] = useState("");
  const [series, setSeries] = useState("");
  const [start, setStart] = useState("1");
  const [noSeries, setNoSeries] = useState(false);
  const [authors, setAuthors] = useState("");
  const [language, setLanguage] = useState(ALONE);
  const [publisher, setPublisher] = useState("");
  const [noPublisher, setNoPublisher] = useState(false);
  const [rating, setRating] = useState<number | null>(null);

  const tags = useMemo(() => tagCounts(books), [books]);
  const same = useMemo(
    () => ({
      series: shared(books, (b) => b.series),
      authors: shared(books, (b) => b.authors),
      language: shared(books, (b) => b.languages[0] ?? ""),
      rating: shared(books, (b) => b.rating ?? 0),
    }),
    [books],
  );

  const pending = newTag.trim();
  const change: Change = {
    ...NO_CHANGE,
    // (a tag typed and not yet added with Enter counts: "Change" adds it)
    tagsAdded: pending && !added.includes(pending) ? [...added, pending] : added,
    tagsRemoved: removed,
    series: noSeries ? { name: "", start: 1 } : series.trim() ? { name: series, start: Number(start.replace(",", ".")) || 1 } : null,
    authors: authorsOf(authors).length ? authorsOf(authors) : null,
    language: language === ALONE ? null : language,
    publisher: noPublisher ? "" : publisher.trim() ? publisher : null,
    rating,
  };
  const fields = fieldsOf(change);
  const changing = fields.length ? books.filter((b, at) => !unchanged(b, change, at)).length : 0;

  // the keyboard: Escape closes, and Tab stays in the dialog while it is open
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    root.current?.querySelector<HTMLElement>(".edit-tag-new")?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        closeEditBooks();
      } else if (e.key === "Tab" && root.current) {
        const stops = [...root.current.querySelectorAll<HTMLElement>("button:not([disabled]), input:not([disabled]), select:not([disabled])")];
        const [first, last] = [stops[0], stops[stops.length - 1]];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last?.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first?.focus();
        }
      }
    };
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("keydown", key, true);
      // (once the key that closed it is over: an Enter that applied the change would else open the book given the focus back)
      setTimeout(() => before?.focus?.(), 0);
    };
  }, []);

  const addTag = () => {
    if (!pending) return;
    if (!added.includes(pending)) setAdded([...added, pending]);
    setRemoved(removed.filter((tag) => tag !== pending));
    setNewTag("");
  };
  const apply = () => {
    if (!changing) return;
    const all = [...books];
    closeEditBooks();
    void actions.edit(all, change);
  };
  const several = t("editMany.several");
  const toggle = (list: string[], tag: string) => (list.includes(tag) ? list.filter((x) => x !== tag) : [...list, tag]);

  return createPortal(
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- a click beside the dialog closes it, Escape does from the keyboard
    <div className="veil" onMouseDown={(e) => e.target === e.currentTarget && closeEditBooks()}>
      <form
        className="panel edit-books"
        role="dialog"
        aria-modal="true"
        aria-labelledby="edit-books-title"
        ref={root}
        onSubmit={(e) => {
          e.preventDefault();
          apply();
        }}
      >
        <h2 id="edit-books-title">{books.length === 1 ? t("editMany.titleOne", { name: books[0].title }) : t("editMany.title", { books: t("count.books", { count: books.length }) })}</h2>
        <div className="book-field book-field-wide">
          <span id="edit-books-tags">{t("book.formTags")}</span>
          <div className="chips edit-tags" role="group" aria-labelledby="edit-books-tags">
            {tags.map(({ tag, count }) => {
              const away = removed.includes(tag);
              return (
                <button
                  key={tag}
                  type="button"
                  className={away ? "chip edit-tag away" : "chip edit-tag"}
                  aria-pressed={away}
                  aria-label={`${tag}, ${t("count.books", { count })}`}
                  title={t(away ? "editMany.keepTag" : "editMany.removeTag")}
                  onClick={() => {
                    setRemoved(toggle(removed, tag));
                    setAdded(added.filter((x) => x !== tag));
                  }}
                >
                  <bdi>{tag}</bdi>
                  {books.length > 1 ? <span className="edit-tag-count">{nf.format(count)}</span> : null}
                  <span aria-hidden="true">{away ? "↺" : "×"}</span>
                </button>
              );
            })}
            {added.map((tag) => (
              <button key={`+${tag}`} type="button" className="chip edit-tag added" title={t("editMany.removeTag")} onClick={() => setAdded(added.filter((x) => x !== tag))}>
                <span aria-hidden="true">+</span>
                <bdi>{tag}</bdi>
                <span aria-hidden="true">×</span>
              </button>
            ))}
          </div>
          <input
            className="edit-tag-new"
            dir="auto"
            value={newTag}
            placeholder={t("editMany.addTag")}
            aria-label={t("editMany.addTag")}
            onChange={(e) => setNewTag(e.currentTarget.value.replace(",", ""))}
            onKeyDown={(e) => {
              if ((e.key === "Enter" || e.key === ",") && pending) {
                e.preventDefault();
                addTag();
              }
            }}
          />
        </div>
        <div className="book-field book-field-wide">
          <span id="edit-books-series">{t("book.formSeries")}</span>
          <div className="edit-books-row">
            <input
              dir="auto"
              aria-labelledby="edit-books-series"
              value={series}
              disabled={noSeries}
              placeholder={noSeries ? "" : (same.series ?? (books.some((b) => b.series) ? several : ""))}
              onChange={(e) => setSeries(e.currentTarget.value)}
            />
            <label className="edit-books-number">
              <span className="muted">{t("book.formNumber")}</span>
              <input inputMode="decimal" value={start} disabled={noSeries || !series.trim()} onChange={(e) => setStart(e.currentTarget.value)} />
            </label>
            <button type="button" className="chip" aria-pressed={noSeries} disabled={!noSeries && !books.some((b) => b.series)} onClick={() => setNoSeries(!noSeries)}>
              {t("editMany.none")}
            </button>
          </div>
        </div>
        <label className="book-field">
          <span>{t("book.formAuthors")}</span>
          <input dir="auto" value={authors} placeholder={same.authors?.join(" & ") ?? several} onChange={(e) => setAuthors(e.currentTarget.value)} />
        </label>
        <label className="book-field">
          <span>{t("book.formLanguage")}</span>
          <select value={language} onChange={(e) => setLanguage(e.currentTarget.value)}>
            <option value={ALONE}>{same.language === null ? several : same.language ? languageName(same.language) : t("book.formLanguageNone")}</option>
            <option value="">{t("book.formLanguageNone")}</option>
            {LANGUAGE_CODES.map((code) => (
              <option key={code} value={code}>
                {languageName(code)}
              </option>
            ))}
          </select>
        </label>
        <div className="book-field">
          <span id="edit-books-publisher">{t("book.publisher")}</span>
          <div className="edit-books-row">
            <input dir="auto" aria-labelledby="edit-books-publisher" value={publisher} disabled={noPublisher} onChange={(e) => setPublisher(e.currentTarget.value)} />
            <button type="button" className="chip" aria-pressed={noPublisher} onClick={() => setNoPublisher(!noPublisher)}>
              {t("editMany.none")}
            </button>
          </div>
        </div>
        <div className="book-field">
          <span id="edit-books-rating">{t("book.rating")}</span>
          <div className="chips" role="radiogroup" aria-labelledby="edit-books-rating">
            {[0, 1, 2, 3, 4, 5].map((n) => (
              <button
                key={n}
                type="button"
                role="radio"
                className={rating === null && same.rating !== null && Math.round(same.rating / 2) === n ? "chip now" : "chip"}
                aria-checked={rating === n}
                onClick={() => setRating(rating === n ? null : n)}
              >
                {n === 0 ? t("book.formRatingNone") : "★".repeat(n)}
              </button>
            ))}
          </div>
        </div>
        <p className="edit-books-said book-field-wide" role="status">
          {!fields.length
            ? " "
            : changing
              ? t("editMany.summary", { books: t("count.books", { count: changing }), fields: new Intl.ListFormat(i18n.language, { type: "conjunction" }).format(fields.map((f) => t(f))) })
              : t("editMany.nothing")}
        </p>
        <div className="book-form-actions">
          <button type="button" className="secondary" onClick={closeEditBooks}>
            {t("book.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!changing}>
            {t("editMany.apply", { books: t("count.books", { count: changing || books.length }) })}
          </button>
        </div>
      </form>
    </div>,
    document.body,
  );
}
