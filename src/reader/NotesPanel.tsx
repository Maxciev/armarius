import { useId, useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "../library";
import type { Note, NoteKind } from "../notes";
import { notesOf, type NotesKept } from "./notesKept";
import type { Reader } from "./reader";

const KINDS: NoteKind[] = ["highlight", "note", "bookmark"];

/** One note of the list: where it is, its passage, its words; pressed, it is gone to. */
function Row({ note, kept, reader }: { note: Note; kept: NotesKept; reader: Reader }) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const percent = new Intl.NumberFormat(i18n.language, { style: "percent" }).format(note.fraction);
  // (a page of a PDF has no chapter to be told by)
  const place = kept.places.get(note.id);
  const name = note.chapter ?? (reader.fixed && place ? t("reader.search.page", { n: new Intl.NumberFormat(i18n.language).format(place.index + 1) }) : null);
  // (a page noted in another format of the book has no words to be found by here: the same part of the book is)
  const near = place === null && !note.text;
  const leave = (then: () => Promise<void>) => () => {
    reader.open(null);
    void then();
  };
  const remove = (e: MouseEvent<HTMLElement>) => {
    // (its button goes with it: the focus stays in the panel)
    e.currentTarget.closest<HTMLElement>(".reading-panel")?.focus({ preventScroll: true });
    void kept.of.remove(note);
  };
  return (
    <li className="reading-noted">
      <button type="button" className="reading-toc-item" onClick={leave(() => kept.of.goTo(note))}>
        <span className="muted small" id={id}>
          {note.kind === "bookmark" ? `${t("reader.notes.bookmark")} · ` : null}
          {name ? (
            <>
              <bdi>{name}</bdi> ·{" "}
            </>
          ) : null}
          {near ? t("reader.notes.near", { percent }) : percent}
        </span>
        {note.text || note.after ? (
          <span className={note.text ? `reading-noted-text reading-noted-${note.colour ?? "plain"}` : "reading-noted-text muted"} dir="auto">
            {note.text || `${note.after}…`}
          </span>
        ) : null}
        {note.words ? (
          <span className="reading-noted-words" dir="auto">
            {note.words}
          </span>
        ) : null}
        {place === null && !near ? <span className="muted small">{t("reader.notes.notFound")}</span> : null}
      </button>
      <span className="reading-noted-do">
        {note.kind === "bookmark" ? null : (
          <button type="button" className="link small" aria-describedby={id} onClick={leave(() => kept.of.edit(note))}>
            {t("book.edit")}
          </button>
        )}
        <button type="button" className="link small" aria-describedby={id} onClick={remove}>
          {t("settings.remove")}
        </button>
      </span>
    </li>
  );
}

/** The panel "Notes": the book's highlights, notes and bookmarks in its order, all or one kind of them. */
export default function NotesPanel({ reader }: { reader: Reader }) {
  const { t, i18n } = useTranslation();
  const [chosen, setChosen] = useState<NoteKind | null>(null);
  const kept = notesOf(reader);
  if (!kept) return null;
  const nf = new Intl.NumberFormat(i18n.language);
  const count = (kind: NoteKind) => kept.list.filter((note) => note.kind === kind).length;
  const kinds = KINDS.filter(count);
  // (the last of a kind removed: all are shown again)
  const only = chosen && kinds.includes(chosen) ? chosen : null;
  const choices: [NoteKind | null, string, number][] = [
    [null, t("reader.notes.kinds.all"), kept.list.length],
    ...kinds.map((kind): [NoteKind, string, number] => [kind, t(`reader.notes.kinds.${kind}`), count(kind)]),
  ];
  return (
    <>
      <div className="reading-notes-head">
        <button
          type="button"
          className="secondary"
          onClick={() => {
            reader.open(null);
            void kept.of.writeHere();
          }}
        >
          {t("reader.notes.writeHere")}
        </button>
        {reader.fixed ? <p className="muted small">{t("reader.notes.fixed")}</p> : null}
        {kept.failed ? (
          <p className="banner banner-error" role="alert">
            {t("reader.notes.notRead")} {errorMessage(kept.failed)}
          </p>
        ) : null}
        {kinds.length > 1 ? (
          <div className="chips" role="radiogroup" aria-label={t("reader.notes.title")}>
            {choices.map(([kind, name, n]) => (
              <button key={kind ?? "all"} type="button" role="radio" className="chip" aria-checked={only === kind} onClick={() => setChosen(kind)}>
                {name} ({nf.format(n)})
              </button>
            ))}
          </div>
        ) : null}
      </div>
      {kept.list.length ? (
        <ul className="reading-toc">{kept.list.map((note) => (only && note.kind !== only ? null : <Row key={note.id} note={note} kept={kept} reader={reader} />))}</ul>
      ) : kept.failed ? null : (
        <p className="muted">{t(reader.fixed ? "reader.notes.noneOnPages" : "reader.notes.none")}</p>
      )}
    </>
  );
}
