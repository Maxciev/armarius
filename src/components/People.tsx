// Settings › People: who reads this library, each with their name and colour (docs/EVERYWHERE.md,
// decisions 6 to 9).

import { useEffect, useId, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { confirmFirst } from "../dialogs";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import {
  FIRST,
  addPerson,
  askLeftOut,
  askPeople,
  atWindow,
  changePerson,
  personColour,
  personName,
  beginAgain,
  giveReader,
  ownerOf,
  removePerson,
  sameName,
  takesShelf,
  usePeople,
  usePeopleAway,
  type Person,
} from "../people";
import { READER_COLORS, type KnownReader } from "../readers";
import type { Settings } from "../types";
import { PersonDot } from "./WhoReads";

/** A name typed in place, saved when the field is left or Enter is pressed; what is refused is put back. */
function NameInPlace({ label, value, required, onSave }: { label: string; value: string; required?: boolean; onSave: (name: string) => Promise<void> }) {
  const [typed, setTyped] = useState<string | null>(null);
  const save = async () => {
    const name = typed?.trim();
    if (name !== undefined && name !== value && (name || !required)) {
      try {
        await onSave(name);
      } catch (e) {
        sayFailed(errorMessage(e));
      }
    }
    setTyped(null);
  };
  return (
    <label className="owner-field person-name">
      <span className="muted small">{label}</span>
      <input
        type="text"
        dir="auto"
        value={typed ?? value}
        maxLength={40}
        autoComplete="off"
        onChange={(e) => setTyped(e.currentTarget.value)}
        onBlur={() => void save()}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
      />
    </label>
  );
}

function PersonLine({ person, people, here, onNamed, onRemove }: { person: Person; people: readonly Person[]; here: boolean; onNamed: () => void; onRemove: () => void }) {
  const { t } = useTranslation();
  const id = useId();
  const name = personName(person, t);
  const paint = (colour: string | null) => changePerson(person.id, { colour }).catch((e: unknown) => sayFailed(errorMessage(e)));
  return (
    <li>
      <div className="person-line">
        <PersonDot colour={personColour(people, person.id)} name={name} />
        <NameInPlace label={t("people.name")} value={person.name} required onSave={(name) => changePerson(person.id, { name }).then(onNamed)} />
        {here ? <span className="muted small">{t("people.here")}</span> : null}
        {/* (without a name nobody could be brought back, as the question says: a name first) */}
        {person.id === FIRST || !person.name ? null : (
          <button type="button" className="link small person-remove" aria-label={t("people.removeOne", { name })} onClick={onRemove}>
            {t("people.remove")}
          </button>
        )}
      </div>
      <span id={id} className="sr-only">
        {t("people.colour", { name })}
      </span>
      <div className="swatches" role="radiogroup" aria-labelledby={id}>
        {READER_COLORS.map((colour, i) => (
          <button
            key={colour}
            type="button"
            role="radio"
            className="swatch"
            style={{ background: colour }}
            aria-checked={personColour(people, person.id) === colour}
            aria-label={t("settings.colorNumber", { number: i + 1 })}
            title={t("settings.colorNumber", { number: i + 1 })}
            onClick={() => void paint(colour)}
          />
        ))}
      </div>
    </li>
  );
}

/** Whose an e-reader is, to be chosen among the people; `onChange` says it. */
function WhoseReader({ people, reader, onChange }: { people: readonly Person[]; reader: KnownReader; onChange: (person: string) => void }) {
  const { t } = useTranslation();
  const owner = ownerOf(people, reader);
  return (
    <label className="owner-field">
      <span className="muted small">{t("settings.readerOwner")}</span>
      <select value={owner ?? ""} onChange={(e) => onChange(e.currentTarget.value)}>
        {owner === null ? (
          <option value="" disabled>
            {t(reader.person ? "people.nobody" : "people.nobodys")}
          </option>
        ) : null}
        {people.map((person) => (
          <option key={person.id} value={person.id}>
            {personName(person, t)}
          </option>
        ))}
      </select>
    </label>
  );
}

/**
 * Whose this e-reader is, once the library has several people, or had: with what it costs that it
 * is nobody's. While their list is away nothing can be chosen, and it is said.
 */
export function ReaderPerson({ reader, onChanged }: { reader: KnownReader; onChanged: () => void }) {
  const { t } = useTranslation();
  const people = usePeople();
  const away = usePeopleAway();
  if (away) return <span className="muted small reader-nobodys">{t("people.away")}</span>;
  const give = async (person: string) => {
    const name = personName(
      people.find((p) => p.id === person)!,
      t,
    );
    if (takesShelf(people, reader, person) && !(await confirmFirst(t("people.takesShelf", { name }), { yes: t("people.give", { name }), no: t("book.cancel") }))) return;
    await giveReader(reader.key, person).then(onChanged, (e: unknown) => sayFailed(errorMessage(e)));
  };
  return (
    <>
      <WhoseReader people={people} reader={reader} onChange={(person) => void give(person)} />
      {ownerOf(people, reader) === null ? <span className="muted small reader-nobodys">{t("people.nobodysHint")}</span> : null}
    </>
  );
}

/** Whoever is being added, among those an e-reader can be given to. */
const NEW = "new";

/**
 * Someone added. The first, whose marks are there already, is given a name with them when they have
 * none; and whose each e-reader is is asked, for those nobody said it of: what is read on it goes to
 * them from then on.
 */
function AddPerson({ people, readers, onReadersChanged }: { people: readonly Person[]; readers: readonly KnownReader[]; onReadersChanged: () => void }) {
  const { t } = useTranslation();
  const [own, setOwn] = useState("");
  const [name, setName] = useState("");
  const [chosen, setChosen] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const unnamed = !people[0].name;
  const who = name.trim();
  const asked = readers.filter((reader) => people.length === 1 || (reader.nobodys && !reader.person));
  const calledFirst = own.trim() || people[0].name;
  // (one that has this first name already is theirs, unless it is said otherwise; one that has yet
  // another name is left as it is, for whoever is added with that name)
  const whose = (reader: KnownReader): string => {
    // (who was chosen may have been removed since)
    const said = chosen[reader.key];
    if (said === NEW || people.some((person) => person.id === said)) return said;
    if (reader.owner && !reader.person && !sameName(reader.owner, calledFirst)) return sameName(reader.owner, who) ? NEW : "";
    return ownerOf(people, reader) ?? "";
  };
  const nameOf = (person: string) =>
    person === NEW
      ? who
      : person === FIRST && calledFirst
        ? calledFirst
        : personName(
            people.find((p) => p.id === person)!,
            t,
          );
  const add = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    try {
      if (unnamed) await changePerson(FIRST, { name: own.trim() });
      // (those of who is there already first: none is nobody's in between)
      const given = asked.map((reader) => [reader.key, whose(reader)] as const);
      for (const [key, person] of given) if (person && person !== NEW) await giveReader(key, person);
      const added = await addPerson(who);
      if (added) for (const [key, person] of given) if (person === NEW) await giveReader(key, added);
      setName("");
      setOwn("");
      setChosen({});
      say(t("people.added", { name: who }));
    } catch (e) {
      sayFailed(errorMessage(e));
    } finally {
      setBusy(false);
      if (asked.length) onReadersChanged();
    }
  };
  return (
    <form className="person-add" onSubmit={(e) => void add(e)}>
      {unnamed ? (
        <label>
          <span>{t("people.own")}</span>
          <input type="text" dir="auto" value={own} maxLength={40} autoComplete="off" onChange={(e) => setOwn(e.currentTarget.value)} />
        </label>
      ) : null}
      <label>
        <span>{t("people.newName")}</span>
        <input type="text" dir="auto" value={name} maxLength={40} autoComplete="off" onChange={(e) => setName(e.currentTarget.value)} />
      </label>
      {who && asked.length ? (
        <fieldset className="person-readers">
          <legend>{t("people.readers")}</legend>
          <p className="muted small">{t("people.readersHint")}</p>
          {asked.map((reader) => (
            <div key={reader.key}>
              <label>
                <span>
                  <bdi>{reader.name || t("reader.familyOther")}</bdi>
                  {reader.owner ? (
                    <>
                      {" · "}
                      <bdi>{reader.owner}</bdi>
                    </>
                  ) : null}
                </span>
                <select value={whose(reader)} onChange={(e) => setChosen({ ...chosen, [reader.key]: e.currentTarget.value })}>
                  {whose(reader) ? null : <option value="">{t("people.nobodys")}</option>}
                  {people.map((person) => (
                    <option key={person.id} value={person.id}>
                      {nameOf(person.id)}
                    </option>
                  ))}
                  <option value={NEW}>{who}</option>
                </select>
              </label>
              {whose(reader) ? null : <span className="muted small">{t("people.nobodysHint")}</span>}
              {takesShelf(people, reader, whose(reader)) ? <span className="muted small">{t("people.takesShelf", { name: nameOf(whose(reader)) })}</span> : null}
            </div>
          ))}
        </fieldset>
      ) : null}
      <button type="submit" className="secondary" disabled={busy || !who || (unnamed && !own.trim())}>
        {t("people.add")}
      </button>
    </form>
  );
}

interface Props {
  /** Without a library, there is nobody to name. */
  library: boolean;
  settings: Settings | null;
  /** Someone removed was at the window: the first is there now. */
  onSettings: (settings: Settings) => void;
  readers: readonly KnownReader[];
  onReadersChanged: () => void;
}

export function PeoplePart({ library, settings, onSettings, readers, onReadersChanged }: Props) {
  const { t } = useTranslation();
  const people = usePeople();
  const away = usePeopleAway();
  useEffect(() => {
    if (library) void askPeople();
  }, [library]);
  // (whose folder came after the list, or that another computer's list does not name)
  const [leftOut, setLeftOut] = useState(0);
  useEffect(() => {
    if (!library || away) return;
    let gone = false;
    void askLeftOut().then((n) => gone || setLeftOut(n));
    return () => void (gone = true);
  }, [library, away, people]);
  const here = atWindow(people, settings?.person);
  const remove = async (person: Person) => {
    const name = personName(person, t);
    if (!(await confirmFirst(t("people.removeConfirm", { name }), { yes: t("people.remove"), no: t("book.cancel"), danger: true }))) return;
    try {
      await removePerson(person.id);
      if (settings?.person === person.id) onSettings({ ...settings, person: null });
      onReadersChanged();
      say(t("people.removed", { name }));
    } catch (e) {
      sayFailed(errorMessage(e));
      void askPeople();
    }
  };
  // (the list may come back by itself, brought by what syncs the folder: only the user knows that it
  // will not)
  const again = async () => {
    if (away && !(await confirmFirst(t("people.againConfirm"), { yes: t("people.again"), no: t("book.cancel") }))) return;
    try {
      await beginAgain(away);
      onReadersChanged();
    } catch (e) {
      sayFailed(errorMessage(e));
      void askPeople();
    }
  };
  if (away)
    return (
      <section className="panel settings" aria-labelledby="t-people">
        <h2 id="t-people">{t("people.title")}</h2>
        <p role="status">{t("people.away")}</p>
        <div className="folder-actions">
          <button type="button" className="secondary" onClick={() => void askPeople()}>
            {t("people.look")}
          </button>
          <button type="button" className="link small" onClick={() => void again()}>
            {t("people.again")}
          </button>
        </div>
      </section>
    );
  return (
    <section className="panel settings" aria-labelledby="t-people">
      <h2 id="t-people">{t("people.title")}</h2>
      <p className="muted">{t(people.length > 1 ? "people.hint" : "people.alone")}</p>
      {people.length > 1 ? (
        <ul className="reader-colors people">
          {people.map((person) => (
            <PersonLine key={person.id} person={person} people={people} here={person.id === here.id} onNamed={onReadersChanged} onRemove={() => void remove(person)} />
          ))}
        </ul>
      ) : null}
      {leftOut && library ? (
        <div className="people-left-out">
          <p role="status">{t("people.leftOut")}</p>
          <button type="button" className="secondary" onClick={() => void again()}>
            {t("people.putBack")}
          </button>
        </div>
      ) : null}
      {library ? <AddPerson people={people} readers={readers} onReadersChanged={onReadersChanged} /> : null}
    </section>
  );
}
