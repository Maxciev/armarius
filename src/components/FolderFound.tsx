import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import i18n, { type TFunction } from "i18next";
import { takeFoundWanted } from "../folderFound";
import { fmtBytes } from "../library";
import { say, sayFailed } from "../messages";
import { fieldOfCard, fieldText, isOwnLine, type FieldValue } from "../ownFields";
import { askPeople, personName, usePeople, type Person } from "../people";
import { languageName } from "../sorting";
import { AcrossBox } from "./AcrossBox";
import { LIBRARY_BIN, type AddedLeft, type CardField, type Conflict, type Found, type Gone, type Keep, type LibraryChanged, type Seen, type Settled, type Side, type Unfinished } from "../types";

interface Props {
  /** Asked again each time it changes: after a reading of the folder. */
  readings: number;
  /** What the window shows of the library changed (a card settled, a book added). */
  onChanged: (changed: LibraryChanged) => void;
  /** Something went to the library's bin: its list is asked again. */
  onBinned: () => void;
}

/** The last part of a path in the library. */
function nameOf(path: string): string {
  return path.replace(/\/$/, "").split("/").pop() ?? path;
}

/** "Author/Title" → "Title". */
function titleOf(book: string | null): string {
  return book ? nameOf(book) : "";
}

/** Says where a thing taken away went, after what was done. */
function goneWords(gone: Gone | null): string {
  if (gone === "libraryBin") return " " + i18n.t("found.goneLibrary", { place: LIBRARY_BIN });
  if (gone === "systemBin") return " " + i18n.t("found.goneSystem");
  return "";
}

/** The label of a card's field: the book page's own where it has one. */
export const FIELD_LABELS: Record<string, string> = {
  title: "book.formTitle",
  authors: "book.formAuthors",
  series: "book.formSeries",
  cycle: "book.formCycle",
  tags: "book.formTags",
  languages: "book.formLanguage",
  published: "book.formPublished",
  publisher: "book.publisher",
  identifiers: "book.identifiers",
  description: "book.formSummary",
  rating: "book.rating",
  files: "book.files",
  reading: "book.readingLabel",
  aside: "readingLife.aside",
  finished: "readingLife.finishedDays",
  sortTitle: "found.fieldSortTitle",
  authorSort: "found.fieldAuthorSort",
  cover: "found.fieldCover",
};

/** The label of a card's line: a field of the user's own by its name. */
export function cardLabel(t: TFunction, name: string): string {
  if (FIELD_LABELS[name]) return t(FIELD_LABELS[name]);
  return isOwnLine(name) ? (fieldOfCard(name)?.name ?? t("fields.gone")) : name;
}

/** A date as the card writes it (`2026-10-17` or `2026-10-17T07:29:58Z`), as the language writes a day; null for any other text. */
function dateText(text: string): string | null {
  const day = /^(\d{4})-(\d{2})-(\d{2})(?:T[\d:.]+(?:Z|[+-]\d{2}:?\d{2})?)?$/.exec(text.trim());
  if (!day) return null;
  // (the day the card names, whatever the computer's time zone)
  const when = new Date(Date.UTC(Number(day[1]), Number(day[2]) - 1, Number(day[3])));
  return Number.isNaN(when.getTime()) ? null : when.toLocaleDateString(i18n.language, { dateStyle: "medium", timeZone: "UTC" });
}

/** A field's value, as words: a list joined, a series with its number, a summary without its markup. */
export function valueText(name: string, value: unknown): string | null {
  if (value === undefined || value === null || value === "") return null;
  if (typeof value === "string" && name !== "description") return dateText(value) ?? value;
  if (typeof value === "string") return new DOMParser().parseFromString(value, "text/html").body.textContent?.trim() || value;
  // the identifiers, each by its kind: "ISBN 978…, Amazon B00…"
  if (name === "identifiers" && typeof value === "object" && !Array.isArray(value)) {
    const said = Object.entries(value as Record<string, unknown>).map(([kind, id]) => `${kind.length <= 4 ? kind.toUpperCase() : kind[0].toUpperCase() + kind.slice(1)} ${String(id)}`);
    return said.length ? said.join(", ") : null;
  }
  if (name === "rating" && typeof value === "number") return i18n.t("book.stars", { count: value, n: new Intl.NumberFormat(i18n.language).format(value) });
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  // where the reader is: read, or being read, and since when
  if (name === "reading" && typeof value === "object" && value && "status" in value) {
    const { status, date } = value as { status: unknown; date?: unknown };
    const said = status === "read" ? i18n.t("book.read") : status === "reading" ? i18n.t("book.reading") : String(status);
    return date ? `${said}, ${dateText(String(date)) ?? String(date)}` : said;
  }
  // the languages by their names ("anglais", not "eng")
  if (name === "languages" && Array.isArray(value)) return value.length ? value.map((code) => languageName(String(code))).join(", ") : null;
  if (Array.isArray(value)) {
    const items = value.map((item) =>
      item && typeof item === "object" && "name" in item
        ? String((item as { name: unknown }).name)
        : typeof item === "object"
          ? JSON.stringify(item)
          : name === "finished"
            ? (dateText(String(item)) ?? String(item))
            : String(item),
    );
    return items.length ? items.join(", ") : null;
  }
  if (typeof value === "object" && value && "name" in value) {
    const { name: called, index } = value as { name: unknown; index?: unknown };
    return index === undefined || index === null ? String(called) : `${String(called)} #${String(index)}`;
  }
  return JSON.stringify(value);
}

export function Value({ name, value }: { name: string; value: unknown }) {
  const { t, i18n } = useTranslation();
  const field = fieldOfCard(name);
  const text = field
    ? fieldText(field, value as FieldValue | null, { yes: t("readerBooks.yes"), no: t("readerBooks.no"), language: i18n.language }) || null
    : typeof value === "boolean"
      ? t(value ? "readerBooks.yes" : "readerBooks.no")
      : valueText(name, value);
  return text === null ? <span className="muted">{t("found.none")}</span> : <span className="found-value">{text}</span>;
}

/** A file, by its name (or, `whole`, its path in the library), its size and its date. */
function FileLine({ file, whole = false }: { file: Seen; whole?: boolean }) {
  const {
    t,
    i18n: { language },
  } = useTranslation();
  const date = new Date(file.modified).toLocaleString(language, { dateStyle: "medium", timeStyle: "short" });
  return (
    <>
      <span className="folder-inline-path" dir="ltr">
        {whole ? file.path : nameOf(file.path)}
      </span>{" "}
      <span className="muted">{t("found.fileSeen", { size: fmtBytes(file.size), date })}</span>
    </>
  );
}

/** The two cards of a conflict, side by side, field by field, and the three ways to settle it. */
function CardConflict({ conflict, busy, settle, labelledBy }: { conflict: Conflict; busy: boolean; settle: (keep: Keep, picks?: Record<string, Side>) => void; labelledBy: string }) {
  const {
    t,
    i18n: { language },
  } = useTranslation();
  const [picks, setPicks] = useState<Record<string, Side>>({});
  const id = useId();
  const crossed = conflict.fields.filter((f) => f.changedBy === null);
  const unpicked = crossed.filter((f) => !picks[f.name]);
  const label = (f: CardField) => cardLabel(t, f.name);
  const when = (file: Seen | null) => (file ? new Date(file.modified).toLocaleString(language, { dateStyle: "medium", timeStyle: "short" }) : "");
  if (conflict.copyUnreadable || conflict.originalUnreadable) {
    return (
      <>
        <p>{conflict.copyUnreadable ? t("found.copyUnreadable") : t("found.originalUnreadable")}</p>
        <div className="folder-actions" role="group" aria-labelledby={labelledBy}>
          {conflict.copyUnreadable ? null : (
            <button type="button" className="secondary" disabled={busy} onClick={() => settle("copy")}>
              {t("found.keepThat")}
            </button>
          )}
          <button type="button" className="secondary" disabled={busy} onClick={() => settle("original")}>
            {t("found.copyToBin")}
          </button>
        </div>
      </>
    );
  }
  return (
    <>
      <AcrossBox className="found-table-wrap">
        <table className="found-table">
          <caption className="sr-only">{t("found.tableCaption", { title: titleOf(conflict.book) })}</caption>
          <thead>
            <tr>
              <th scope="col">{t("found.field")}</th>
              <th scope="col">
                {t("found.thisOne")}
                <span className="muted found-when">{when(conflict.original)}</span>
              </th>
              <th scope="col">
                {t("found.thatOne")}
                <span className="muted found-when">{when(conflict.copy)}</span>
              </th>
              <th scope="col">{t("found.both")}</th>
            </tr>
          </thead>
          <tbody>
            {conflict.fields.map((f) => (
              <tr key={f.name}>
                <th scope="row">{label(f)}</th>
                <td>
                  <Value name={f.name} value={f.original} />
                </td>
                <td>
                  <Value name={f.name} value={f.copy} />
                </td>
                <td>
                  {f.changedBy ? (
                    t(f.changedBy === "original" ? "found.fromThis" : "found.fromThat")
                  ) : (
                    <fieldset className="found-pick">
                      <legend>{t("found.bothChanged", { field: label(f) })}</legend>
                      {(["original", "copy"] as Side[]).map((side) => (
                        <label key={side}>
                          <input type="radio" name={`${id}-${f.name}`} checked={picks[f.name] === side} onChange={() => setPicks((p) => ({ ...p, [f.name]: side }))} />{" "}
                          {t(side === "original" ? "found.fromThis" : "found.fromThat")}
                        </label>
                      ))}
                    </fieldset>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </AcrossBox>
      {conflict.same ? <p className="muted">{t("found.same")}</p> : null}
      {unpicked.length ? (
        <p className="muted" id={`${id}-needs`}>
          {t("found.keepBothNeeds", { fields: unpicked.map(label).join(", ") })}
        </p>
      ) : null}
      <div className="folder-actions" role="group" aria-labelledby={labelledBy}>
        <button type="button" className="secondary" disabled={busy} onClick={() => settle("original")}>
          {t("found.keepThis")}
        </button>
        <button type="button" className="secondary" disabled={busy} onClick={() => settle("copy")}>
          {t("found.keepThat")}
        </button>
        <button type="button" className="primary" disabled={busy || unpicked.length > 0} aria-describedby={unpicked.length ? `${id}-needs` : undefined} onClick={() => settle("both", picks)}>
          {t("found.keepBoth")}
        </button>
      </div>
    </>
  );
}

/** A copy of a book's file, a cover or another file beside the one under its own name: which stays. */
function FileConflict({ conflict, busy, settle, labelledBy }: { conflict: Conflict; busy: boolean; settle: (keep: Keep) => void; labelledBy: string }) {
  const { t } = useTranslation();
  if (!conflict.original) {
    return (
      <>
        <p>
          <FileLine file={conflict.copy} />
        </p>
        <div className="folder-actions" role="group" aria-labelledby={labelledBy}>
          <button type="button" className="secondary" disabled={busy} onClick={() => settle("original")}>
            {t("found.toBin")}
          </button>
        </div>
      </>
    );
  }
  return (
    <>
      <dl className="found-files">
        <dt>{t("found.thisOne")}</dt>
        <dd>
          <FileLine file={conflict.original} />
        </dd>
        <dt>{t("found.thatOne")}</dt>
        <dd>
          <FileLine file={conflict.copy} />
        </dd>
      </dl>
      <div className="folder-actions" role="group" aria-labelledby={labelledBy}>
        <button type="button" className="secondary" disabled={busy} onClick={() => settle("original")}>
          {t("found.keepThis")}
        </button>
        <button type="button" className="secondary" disabled={busy} onClick={() => settle("copy")}>
          {t("found.keepThat")}
        </button>
      </div>
    </>
  );
}

function conflictTitle(c: Conflict): string {
  const title = titleOf(c.book);
  if (!c.original) return i18n.t("found.lone", { name: nameOf(c.copy.path) });
  if (c.of === "card") return i18n.t("found.card", { title });
  if (c.of === "cover") return i18n.t("found.cover", { title });
  if (c.of === "bookFile") return i18n.t("found.bookFile", { title, name: nameOf(c.original.path) });
  return isFieldsFile(c) ? i18n.t("found.fields") : i18n.t("found.other", { name: c.original.path });
}

/** Whoever's marks these are (`.armarius/people/<id>/`), for the path says their identity alone. */
const whoseMarks = (c: Conflict, people: readonly Person[]) => people.find((person) => c.copy.path.startsWith(`.armarius/people/${person.id}/`));

/** The file of the library's own fields (`fields.rs`): whichever version stays, the other's fields are added to it. */
const isFieldsFile = (c: Conflict): boolean => c.original?.path.toLowerCase() === ".armarius/fields.json";

/**
 * What the last reading found, with what the last taking in left (`found::Found::left` on the
 * Rust side): the files of the books it could not take in, where they are. An answer without it
 * (the made-up one the browser shows) has none.
 */
type FoundHere = Found & { left?: Seen[] };

/** What a half-written file was to become. */
function becomesText(u: Unfinished): string {
  const book = u.becomes?.split("/").slice(0, 2).join("/") ?? "";
  const name = nameOf(u.becomes ?? "");
  switch (u.becomesWhat) {
    case "card":
      return i18n.t("found.becomesCard", { book });
    case "cover":
      return i18n.t("found.becomesCover", { book });
    case "bookFile":
      return i18n.t("found.becomesBookFile", { book, name });
    case "history":
      return i18n.t("found.becomesHistory", { book });
    default:
      return i18n.t("found.becomesOther", { name: u.becomes ?? "" });
  }
}

/**
 * What the last reading of the whole folder found that is no book, in "My library": the copies
 * a sync tool left after a conflict, the files a cut left half written, the books' folders an
 * adding cut before their card, the cards that cannot be read; and for each, what can be done.
 * Nothing is written, nor taken away, but by a button here. First, the books a taking in could
 * not take in (another program held their file): named until Armarius takes them in by itself,
 * which the Rust side does when this is asked, as soon as their file can be read (session 75a).
 */
export function FolderFound({ readings, onChanged, onBinned }: Props) {
  const {
    t,
    i18n: { language },
  } = useTranslation();
  const people = usePeople();
  const [found, setFound] = useState<FoundHere | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const ids = useId();
  const nf = new Intl.NumberFormat(language);

  const load = useCallback(() => {
    invoke<FoundHere>("library_found").then(setFound, (e) => sayFailed(i18n.t("found.notRead"), e));
  }, []);
  useEffect(load, [load, readings]);
  // come from the line in the messages: shown, and the focus brought here
  // (and after a thing settled, whose buttons went with it: the focus comes back to the heading
  // rather than to the top of the page)
  const refocus = useRef(false);
  useEffect(() => {
    if (found && takeFoundWanted()) {
      heading.current?.scrollIntoView({ block: "start" });
      heading.current?.focus();
    } else if (found && refocus.current) {
      refocus.current = false;
      if (!document.activeElement || document.activeElement === document.body) heading.current?.focus({ preventScroll: true });
    }
  }, [found]);

  const run = async (path: string, work: () => Promise<string>) => {
    setBusy(path);
    try {
      say(await work(), { about: nameOf(path) });
    } catch (e) {
      sayFailed(i18n.t("found.notDone", { name: nameOf(path) }), e);
    } finally {
      setBusy(null);
      refocus.current = true;
      load();
    }
  };

  const settle = (c: Conflict, keep: Keep, picks: Record<string, Side> = {}) =>
    run(c.copy.path, async () => {
      const done = await invoke<Settled>("library_settle_conflict", { copy: c.copy.path, keep, picks });
      onChanged(done.changed);
      // (a copy of the list of people: who there is may be others)
      if (c.copy.path.startsWith(".armarius/people")) void askPeople();
      if (done.gone === "libraryBin") onBinned();
      const name = nameOf(keep === "copy" ? c.copy.path : (c.original?.path ?? c.copy.path));
      const said = keep === "both" ? t("found.keptBoth", { title: titleOf(c.book) }) : c.original ? t("found.kept", { name }) : t("found.takenAway", { name: nameOf(c.copy.path) });
      return said + goneWords(done.gone);
    });

  const takeAway = (u: Unfinished) =>
    run(u.path, async () => {
      const done = await invoke<Settled>("library_take_away", { path: u.path });
      onChanged(done.changed);
      if (done.gone === "libraryBin") onBinned();
      return t("found.takenAway", { name: u.folder ? u.path.replace(/\/$/, "") : nameOf(u.path) }) + goneWords(done.gone);
    });

  const addLeft = (u: Unfinished) =>
    run(u.path, async () => {
      const done = await invoke<AddedLeft>("library_add_left", { folder: u.path });
      if (done.report.added.length || done.report.duplicates.length) onChanged({ books: [], gone: [], whole: true });
      if (done.gone === "libraryBin") onBinned();
      if (!done.gone) {
        const why = done.report.failed.map((f) => f.detail).join("; ");
        throw { code: "booksFailed", detail: why };
      }
      return (done.report.added.length ? t("found.added", { name: u.path.replace(/\/$/, "") }) : t("found.alreadyThere", { name: u.path.replace(/\/$/, "") })) + goneWords(done.gone);
    });

  if (!found) return null;
  const left = found.left ?? [];
  const copies = found.copies ?? [];
  const nothing = !left.length && !found.conflicts.length && !found.unfinished.length && !found.unreadable.length && !copies.length;
  return (
    <section className="found" aria-labelledby="t-found">
      <h3 id="t-found" ref={heading} tabIndex={-1}>
        {t("found.title")}
      </h3>
      {nothing ? <p className="muted">{t("found.nothing")}</p> : null}

      {left.length ? (
        <>
          <h4>{t("found.leftHead", { count: left.length, n: nf.format(left.length) })}</h4>
          <ul className="folder-problems">
            {left.map((f) => (
              <li key={f.path}>
                <FileLine file={f} whole />
              </li>
            ))}
          </ul>
          <p className="muted">{t("found.leftAlone")}</p>
        </>
      ) : null}

      {found.conflicts.length ? (
        <>
          <h4>{t("found.conflictsHead", { n: nf.format(found.conflicts.length) })}</h4>
          <p className="muted">{t("found.conflictsHint")}</p>
          <ul className="found-list">
            {found.conflicts.map((c, n) => {
              // (an id names no path: a path holds spaces, which separate the ids of aria-labelledby)
              const headingId = `${ids}-c${n}`;
              return (
                <li key={c.copy.path}>
                  <article className="found-item" aria-labelledby={headingId}>
                    <h5 id={headingId}>{conflictTitle(c)}</h5>
                    <p className="muted folder-inline-path" dir="ltr">
                      {c.copy.path}
                    </p>
                    {isFieldsFile(c) ? <p>{t("found.fieldsHint")}</p> : null}
                    {whoseMarks(c, people) ? (
                      <p>
                        <bdi>{personName(whoseMarks(c, people)!, t)}</bdi>
                      </p>
                    ) : null}
                    {c.of === "card" && c.original ? (
                      <CardConflict conflict={c} busy={busy !== null} labelledBy={headingId} settle={(keep, picks) => void settle(c, keep, picks)} />
                    ) : (
                      <FileConflict conflict={c} busy={busy !== null} labelledBy={headingId} settle={(keep) => void settle(c, keep)} />
                    )}
                  </article>
                </li>
              );
            })}
          </ul>
        </>
      ) : null}

      {found.unfinished.length ? (
        <>
          <h4>{t("found.unfinishedHead", { n: nf.format(found.unfinished.length) })}</h4>
          <p className="muted">{t("found.unfinishedHint")}</p>
          <ul className="found-list">
            {found.unfinished.map((u, n) => {
              const headingId = `${ids}-u${n}`;
              return (
                <li key={u.path}>
                  <article className="found-item" aria-labelledby={headingId}>
                    {u.folder ? (
                      <>
                        <h5 id={headingId}>{t("found.folderHead", { folder: u.path.replace(/\/$/, "") })}</h5>
                        <p className="muted">{t("found.folderHint")}</p>
                        {u.holds.length ? (
                          <>
                            <p>{t("found.holds")}</p>
                            <ul className="folder-problems">
                              {u.holds.map((f) => (
                                <li key={f.path}>
                                  <FileLine file={f} />
                                </li>
                              ))}
                            </ul>
                          </>
                        ) : (
                          <p>{t("found.holdsNothing")}</p>
                        )}
                        {u.addable ? null : <p className="muted">{t("found.notAddable")}</p>}
                        <div className="folder-actions" role="group" aria-labelledby={headingId}>
                          {u.addable ? (
                            <button type="button" className="primary" disabled={busy !== null} onClick={() => void addLeft(u)}>
                              {t("found.addIt")}
                            </button>
                          ) : null}
                          <button type="button" className="secondary" disabled={busy !== null} onClick={() => void takeAway(u)}>
                            {t("found.toBin")}
                          </button>
                        </div>
                      </>
                    ) : (
                      <>
                        <h5 id={headingId}>{t("found.part", { name: nameOf(u.path) })}</h5>
                        <p className="muted folder-inline-path" dir="ltr">
                          {u.path}
                        </p>
                        {u.file ? (
                          <p>
                            <FileLine file={u.file} />
                          </p>
                        ) : null}
                        <p>
                          {becomesText(u)} {u.wholeThere ? t("found.wholeThere") : t("found.notThere")}
                        </p>
                        <div className="folder-actions" role="group" aria-labelledby={headingId}>
                          <button type="button" className="secondary" disabled={busy !== null} onClick={() => void takeAway(u)}>
                            {t("found.toBin")}
                          </button>
                        </div>
                      </>
                    )}
                  </article>
                </li>
              );
            })}
          </ul>
        </>
      ) : null}

      {found.unreadable.length ? (
        <>
          <h4>{t("found.unreadableHead", { n: nf.format(found.unreadable.length) })}</h4>
          <ul className="folder-problems" dir="ltr">
            {found.unreadable.slice(0, 50).map((f) => (
              <li key={f}>{f}</li>
            ))}
          </ul>
        </>
      ) : null}

      {copies.length ? (
        <>
          <h4>{t("found.copiesHead", { n: nf.format(copies.length) })}</h4>
          <p className="muted">{t("found.copiesHint")}</p>
          <ul className="folder-problems">
            {copies.slice(0, 50).map((c) => (
              <li key={c.folder}>
                <span className="folder-inline-path" dir="ltr">
                  {c.folder}
                </span>{" "}
                <span className="muted">{t("found.copyOf", { folder: c.of })}</span>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </section>
  );
}
