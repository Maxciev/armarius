// The library's own fields in the form of one book and in the dialog of several: a box for each, by
// its kind. Loaded with the form it is drawn in (`BookPage.tsx`, `EditDialog.tsx`): the window's
// first file does not carry it.

import { useId } from "react";
import { useTranslation } from "react-i18next";
import { shared } from "../editBooks";
import { fieldText, numberTyped, typedOf, valueTyped, type Drafts, type Field, type FieldValues, type FieldWords } from "../ownFields";
import type { Book } from "../types";
import { COMMAS } from "../completing";
import { NameBox } from "./NameBox";
import { StarsChoice } from "./StarsChoice";

/** "Unchanged" (a select's value while the field is left alone). */
const ALONE = "*";
/** A text longer than this has a box of several lines. */
const LONG = 80;

interface Props {
  fields: readonly Field[];
  /** The books edited: one, or several. */
  books: readonly Pick<Book, "fields">[];
  /** What is typed, by field. With several books, a field not named is left alone and an empty one is emptied. */
  drafts: Drafts;
  onDraft: (id: string, typed: string | undefined) => void;
  /** The dialog of several books: what they share is shown behind each box, and "None" empties it. */
  many?: boolean;
}

export default function FieldInputs({ fields, ...rest }: Props) {
  return (
    <>
      {fields.map((field) => (
        <FieldInput key={field.id} field={field} {...rest} />
      ))}
    </>
  );
}

function FieldInput({ field, books, drafts, onDraft, many = false }: Omit<Props, "fields"> & { field: Field }) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const words: FieldWords = { yes: t("readerBooks.yes"), no: t("readerBooks.no"), language: i18n.language };
  const all = books as readonly Book[];
  const some = all.some((book) => book.fields?.[field.id] !== undefined);
  const same = shared(all, (book) => (book.fields as FieldValues | undefined)?.[field.id] ?? null);
  // what the books hold now, said behind the box of several
  const now = !some ? "" : same === null ? t("editMany.several") : fieldText(field, same, words);
  const draft = drafts[field.id];
  const typed = draft ?? "";
  // (emptied by "None": the box waits, closed, until "None" is let go)
  const none = many && draft === "";
  const bad = typed !== "" && valueTyped(field.kind, typed) === undefined;
  const wrong = !bad ? "" : t(field.kind === "number" && !Number.isFinite(numberTyped(typed)) ? "fields.badNumber" : field.kind === "date" ? "fields.badDate" : "fields.tooLong");
  // (a box emptied by hand, with several books, leaves the field alone: "None" is what empties it)
  const type = (text: string) => onDraft(field.id, many && !text ? undefined : text);

  if (field.kind === "yesNo" || field.kind === "choice") {
    const kept = !many && typeof same === "string" && !field.choices?.includes(same) ? [same] : [];
    const options: [string, string][] =
      field.kind === "yesNo"
        ? [
            ["yes", words.yes],
            ["no", words.no],
          ]
        : // (a value the choice no longer offers stays the book's until another is chosen)
          [...kept, ...(field.choices ?? [])].map((choice) => [choice, choice]);
    return (
      <label className="book-field">
        <span dir="auto">{field.name}</span>
        <select value={many && draft === undefined ? ALONE : typed} onChange={(e) => onDraft(field.id, e.currentTarget.value === ALONE ? undefined : e.currentTarget.value)}>
          {many ? <option value={ALONE}>{now || t("editMany.noChange")}</option> : null}
          <option value="">{many ? t("editMany.none") : "—"}</option>
          {options.map(([value, said]) => (
            <option key={value} value={value}>
              {said}
            </option>
          ))}
        </select>
      </label>
    );
  }

  if (field.kind === "number" && field.stars) {
    const stars = typeof same === "number" ? Math.round(same) : null;
    return (
      <div className="book-field">
        <span id={id} dir="auto">
          {field.name}
        </span>
        <StarsChoice
          value={many && draft === undefined ? null : Math.round(Number(typed) || 0)}
          onChange={(n) => onDraft(field.id, n === null ? undefined : n ? String(n) : "")}
          labelledBy={id}
          unchanged={many}
          now={many ? stars : null}
        />
      </div>
    );
  }

  const saved = many ? "" : typedOf(field.kind, same);
  const box = {
    id,
    dir: "auto" as const,
    value: typed,
    disabled: none,
    placeholder: many && !none ? now : undefined,
    "aria-invalid": bad || undefined,
    // (what is not a value is said by the box itself when the form is sent, which waits)
    ref: (input: HTMLInputElement | HTMLTextAreaElement | null) => input?.setCustomValidity(wrong),
  };
  const input =
    // (as it was when the form opened: a box does not change under the hand that types)
    field.kind === "text" && (saved.length > LONG || saved.includes("\n")) ? (
      <textarea {...box} rows={4} onChange={(e) => type(e.currentTarget.value)} />
    ) : field.kind === "text" || field.kind === "list" ? (
      <NameBox kind={`field:${field.id}`} label={field.name} separator={field.kind === "list" ? COMMAS : undefined} value={typed} onText={type}>
        {(names, onText) => <input {...box} {...names} type="text" onChange={(e) => onText(e.currentTarget.value)} />}
      </NameBox>
    ) : (
      <input {...box} type={field.kind === "date" ? "date" : "text"} inputMode={field.kind === "number" ? "decimal" : undefined} onChange={(e) => type(e.currentTarget.value)} />
    );
  return (
    <div className={field.kind === "list" || saved.length > LONG ? "book-field book-field-wide" : "book-field"}>
      <label htmlFor={id} dir="auto">
        {field.name}
      </label>
      {many ? (
        <div className="edit-books-row">
          {input}
          <button
            type="button"
            className="chip"
            aria-pressed={none}
            aria-label={`${t("editMany.none")} · ${field.name}`}
            disabled={!none && !some}
            onClick={() => onDraft(field.id, none ? undefined : "")}
          >
            {t("editMany.none")}
          </button>
        </div>
      ) : (
        input
      )}
      {many && field.kind === "date" && now && !typed && !none ? <span className="muted small">{now}</span> : null}
      {field.kind === "list" ? <span className="muted small">{t("book.formTagsHint")}</span> : null}
      {wrong ? <span className="own-error small">{wrong}</span> : null}
    </div>
  );
}
