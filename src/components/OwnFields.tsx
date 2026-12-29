// Settings › My library, "Fields of your own" (docs/OWN-FIELDS.md): the fields the user adds to the
// books of this library, made, named, put in order and removed. Each change is written as it is
// made; nothing here writes on a book.

import { useId, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { confirmFirst } from "../dialogs";
import { inOrder } from "../inOrder";
import { errorMessage } from "../library";
import { FIELD_KINDS, MOST, colon, nameAsked, plainName, tellFields, useFields, useFieldsKnown, valuesTyped, type Field, type FieldKind } from "../ownFields";
import { sayDone, sayWhat } from "../undo";

/** Each change is made on the fields as the one before left them. */
const inTurn = inOrder();

/** A field being made, or changed: `was` is the one changed. */
interface Typed {
  was: Field | null;
  name: string;
  kind: FieldKind;
  choices: string;
  stars: boolean;
}
const NOTHING: Typed = { was: null, name: "", kind: "text", choices: "", stars: false };

export function OwnFields() {
  const { t, i18n } = useTranslation();
  const id = useId();
  const fields = useFields();
  const known = useFieldsKnown();
  const [typed, setTyped] = useState<Typed>(NOTHING);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  if (!known) return null;

  /** Runs one change; the fields as they are after it, or null when it failed. */
  const change = async (what: () => Promise<Field[]>): Promise<Field[] | null> => {
    setError(null);
    setBusy(true);
    try {
      const now = await inTurn(what);
      tellFields(now);
      return now;
    } catch (why) {
      setError(why);
      return null;
    } finally {
      setBusy(false);
    }
  };

  const name = plainName(typed.name);
  const choices = valuesTyped(typed.choices);
  const choosing = typed.kind === "choice";
  // (two names the search box cannot tell apart are one)
  const clash = name ? fields.find((field) => field.id !== typed.was?.id && nameAsked(field.name) === nameAsked(name)) : undefined;
  const full = !typed.was && fields.length >= MOST.fields;
  const tooMany = choosing && choices.length > MOST.choices;
  const ready = !!name && !clash && !full && !tooMany && (!choosing || choices.length > 0);

  const save = async (e: FormEvent) => {
    e.preventDefault();
    if (!ready || busy) return;
    const { was, kind, stars } = typed;
    const starred = kind === "number" && stars;
    const saved = was
      ? await change(() => invoke<Field[]>("field_change", { id: was.id, change: { name, ...(choosing ? { choices } : {}), ...(kind === "number" ? { stars } : {}) } }))
      : await change(() => invoke<Field[]>("field_create", { name, kind, choices: choosing ? choices : null }));
    if (!saved) return;
    setTyped(NOTHING);
    // (stars are a change of the field once made: making it does not take them)
    const made = was || !starred ? undefined : saved.find((field) => !fields.some((other) => other.id === field.id));
    if (made) await change(() => invoke<Field[]>("field_change", { id: made.id, change: { stars: true } }));
  };

  const move = (field: Field, before: Field | undefined) => change(() => invoke<Field[]>("field_change", { id: field.id, change: { before: before?.id ?? null } }));

  const remove = async (field: Field) => {
    setError(null);
    let books: number;
    try {
      books = await invoke<number>("field_books", { id: field.id });
    } catch (why) {
      // (how many books it would touch is not known: it is not asked blindly)
      setError(why);
      return;
    }
    const asked = books ? t("fields.removeConfirm", { name: field.name, books: t("count.books", { count: books }) }) : t("fields.removeEmpty", { name: field.name });
    if (!(await confirmFirst(asked, { yes: t("settings.remove"), no: t("book.cancel"), danger: true }))) return;
    if (!(await change(() => invoke<Field[]>("field_remove", { id: field.id })))) return;
    if (typed.was?.id === field.id) setTyped(NOTHING);
    // (its column stays chosen, unseen: Ctrl+Z brings the field back, and its column with it)
    await sayDone(sayWhat({ kind: "fieldRemoved", count: 1, name: field.name }));
  };

  const wrong = full ? t("errors.fieldTooMany") : clash ? t("errors.fieldNameTaken", { detail: clash.name }) : tooMany ? t("fields.tooManyChoices", { n: MOST.choices }) : "";
  return (
    <section className="found" aria-labelledby={`${id}-t`}>
      <h3 id={`${id}-t`}>{t("fields.title")}</h3>
      <p className="muted">{t("fields.hint")}</p>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {fields.length ? (
        <ul className="found-list rule-list" aria-labelledby={`${id}-t`}>
          {fields.map((field, at) => (
            <li key={field.id} className="bin-item">
              <div>
                <strong>
                  <bdi>{field.name}</bdi>
                </strong>
                <span className="rule-reason small muted">
                  {t(field.stars ? "fields.kinds.stars" : `fields.kinds.${field.kind}`)}
                  {field.kind === "choice" && field.choices?.length ? <bdi>{`${colon(i18n.language)}${field.choices.join(", ")}`}</bdi> : null}
                </span>
              </div>
              <span className="rule-actions">
                <button
                  type="button"
                  className="link field-move"
                  aria-label={`${t("fields.up")} · ${field.name}`}
                  title={t("fields.up")}
                  disabled={busy || at === 0}
                  onClick={() => void move(field, fields[at - 1])}
                >
                  <span aria-hidden="true">↑</span>
                </button>
                <button
                  type="button"
                  className="link field-move"
                  aria-label={`${t("fields.down")} · ${field.name}`}
                  title={t("fields.down")}
                  disabled={busy || at === fields.length - 1}
                  onClick={() => void move(field, fields[at + 2])}
                >
                  <span aria-hidden="true">↓</span>
                </button>
                <button
                  type="button"
                  className="link"
                  aria-label={`${t("mail.change")} · ${field.name}`}
                  disabled={busy}
                  onClick={() => setTyped({ was: field, name: field.name, kind: field.kind, choices: (field.choices ?? []).join(", "), stars: !!field.stars })}
                >
                  {t("mail.change")}
                </button>
                <button type="button" className="link" aria-label={`${t("settings.remove")} · ${field.name}`} disabled={busy} onClick={() => void remove(field)}>
                  {t("settings.remove")}
                </button>
              </span>
            </li>
          ))}
        </ul>
      ) : null}
      <form className="key-form rule-form" aria-label={typed.was ? `${t("mail.change")} · ${typed.was.name}` : t("fields.add")} onSubmit={(e) => void save(e)}>
        <label>
          {t("fields.name")}
          <input
            type="text"
            dir="auto"
            maxLength={MOST.name}
            value={typed.name}
            aria-invalid={clash ? true : undefined}
            aria-describedby={wrong ? `${id}-wrong` : undefined}
            onChange={(e) => setTyped({ ...typed, name: e.currentTarget.value })}
          />
        </label>
        {/* (a field's kind is chosen once: its values are of that kind) */}
        {typed.was ? null : (
          <label className="field-kind">
            {t("fields.kind")}
            <select value={typed.kind} onChange={(e) => setTyped({ ...typed, kind: e.currentTarget.value as FieldKind })}>
              {FIELD_KINDS.map((kind) => (
                <option key={kind} value={kind}>
                  {t(`fields.kinds.${kind}`)}
                </option>
              ))}
            </select>
          </label>
        )}
        {choosing ? (
          <label>
            {t("fields.choices")}
            <input type="text" dir="auto" value={typed.choices} onChange={(e) => setTyped({ ...typed, choices: e.currentTarget.value })} />
          </label>
        ) : null}
        {typed.kind === "number" ? (
          <label className="check field-stars">
            <input type="checkbox" checked={typed.stars} onChange={(e) => setTyped({ ...typed, stars: e.currentTarget.checked })} /> {t("fields.stars")}
          </label>
        ) : null}
        <span className="rule-actions">
          <button type="submit" className="secondary" disabled={!ready || busy}>
            {typed.was ? t("book.save") : t("mail.add")}
          </button>
          {typed.was ? (
            <button type="button" className="link" onClick={() => setTyped(NOTHING)}>
              {t("book.cancel")}
            </button>
          ) : null}
        </span>
      </form>
      {wrong ? (
        <p id={`${id}-wrong`} className="own-error small" role="status">
          {wrong}
        </p>
      ) : null}
    </section>
  );
}
