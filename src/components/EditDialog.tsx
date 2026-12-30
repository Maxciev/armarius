import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Book } from "../types";
import type { BookActions } from "../bookActions";
import { manyChanges, useFields, type Drafts } from "../ownFields";
import { LANGUAGE_CODES, languageName } from "../sorting";
import { Dialog } from "./Dialog";
import FieldInputs from "./FieldInputs";
import { NameBox } from "./NameBox";
import { StarsChoice } from "./StarsChoice";
import { NO_CHANGE, closeEditBooks, fieldsOf, shared, tagCounts, unchanged, type Change } from "../editBooks";

/** Splits authors typed on one line: "A & B". */
const authorsOf = (text: string) =>
  text
    .split("&")
    .map((a) => a.trim())
    .filter(Boolean);

/** The number typed for the first book of the series: 0 included (a prequel's), 1 when it is not a number. */
function startOf(text: string): number {
  const number = Number(text.trim().replace(",", "."));
  return text.trim() && Number.isFinite(number) && number >= 0 ? number : 1;
}

/** "Unchanged" (the select's value while the language is left alone). */
const ALONE = "*";

/** The dialog itself, a file of its own: loaded when it is first opened (see `EditBooks.tsx`). */
export default function EditDialog({ books, actions }: { books: readonly Book[]; actions: BookActions }) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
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
  const own = useFields();
  const [drafts, setDrafts] = useState<Drafts>({});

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
    series: noSeries ? { name: "", start: 1 } : series.trim() ? { name: series, start: startOf(start) } : null,
    authors: authorsOf(authors).length ? authorsOf(authors) : null,
    language: language === ALONE ? null : language,
    publisher: noPublisher ? "" : publisher.trim() ? publisher : null,
    rating,
  };
  const ownChanges = manyChanges(own, drafts);
  if (Object.keys(ownChanges).length) change.fields = ownChanges;
  const fields = [...fieldsOf(change).map((f) => t(f)), ...own.filter((f) => f.id in ownChanges).map((f) => f.name)];
  const changing = fields.length ? books.filter((b, at) => !unchanged(b, change, at)).length : 0;

  const addTag = (name = pending) => {
    if (!name) return;
    if (!added.includes(name)) setAdded([...added, name]);
    setRemoved(removed.filter((tag) => tag !== name));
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

  return (
    <Dialog
      as="form"
      className="panel edit-books"
      labelledBy="edit-books-title"
      first=".edit-tag-new"
      onClose={closeEditBooks}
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
        <NameBox
          kind="tags"
          label={t("editMany.addTag")}
          value={newTag}
          onTaken={addTag}
          onText={(text) => {
            // a comma ends a tag: a list pasted gives its tags, the last one still being typed
            const parts = text.split(",");
            const ended = parts
              .slice(0, -1)
              .map((tag) => tag.trim())
              .filter(Boolean);
            if (ended.length) {
              setAdded([...added, ...ended.filter((tag, at) => !added.includes(tag) && ended.indexOf(tag) === at)]);
              setRemoved(removed.filter((tag) => !ended.includes(tag)));
            }
            setNewTag(ended.length ? parts[parts.length - 1].trimStart() : parts[parts.length - 1]);
          }}
        >
          {(box, onText) => (
            <input
              className="edit-tag-new"
              dir="auto"
              placeholder={t("editMany.addTag")}
              aria-label={t("editMany.addTag")}
              {...box}
              onChange={(e) => onText(e.currentTarget.value)}
              onKeyDown={(e) => {
                if ((e.key === "Enter" || e.key === ",") && pending) {
                  e.preventDefault();
                  addTag();
                }
              }}
            />
          )}
        </NameBox>
      </div>
      <div className="book-field book-field-wide">
        <span id="edit-books-series">{t("book.formSeries")}</span>
        <div className="edit-books-row">
          <NameBox kind="series" label={t("book.formSeries")} value={series} onText={setSeries}>
            {(box, onText) => (
              <input
                dir="auto"
                aria-labelledby="edit-books-series"
                {...box}
                disabled={noSeries}
                placeholder={noSeries ? "" : (same.series ?? (books.some((b) => b.series) ? several : ""))}
                onChange={(e) => onText(e.currentTarget.value)}
              />
            )}
          </NameBox>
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
        <NameBox kind="authors" label={t("book.formAuthors")} separator={/&/} value={authors} onText={setAuthors}>
          {(box, onText) => <input dir="auto" placeholder={same.authors?.join(" & ") ?? several} {...box} onChange={(e) => onText(e.currentTarget.value)} />}
        </NameBox>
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
          <NameBox kind="publishers" label={t("book.publisher")} value={publisher} onText={setPublisher}>
            {(box, onText) => <input dir="auto" aria-labelledby="edit-books-publisher" {...box} disabled={noPublisher} onChange={(e) => onText(e.currentTarget.value)} />}
          </NameBox>
          <button type="button" className="chip" aria-pressed={noPublisher} onClick={() => setNoPublisher(!noPublisher)}>
            {t("editMany.none")}
          </button>
        </div>
      </div>
      <div className="book-field book-field-wide">
        <span id="edit-books-rating">{t("book.rating")}</span>
        <StarsChoice value={rating} onChange={setRating} labelledBy="edit-books-rating" unchanged now={same.rating === null ? null : Math.round(same.rating / 2)} />
      </div>
      <FieldInputs fields={own} books={books} drafts={drafts} onDraft={(id, typed) => setDrafts(({ [id]: _, ...others }) => (typed === undefined ? others : { ...others, [id]: typed }))} many />
      <p className="edit-books-said book-field-wide" role="status">
        {!fields.length
          ? " "
          : changing
            ? t("editMany.summary", { books: t("count.books", { count: changing }), fields: new Intl.ListFormat(i18n.language, { type: "conjunction" }).format(fields) })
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
    </Dialog>
  );
}
