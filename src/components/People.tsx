// Settings › People: who reads this library, each with their name and colour (docs/EVERYWHERE.md,
// decisions 6 to 9). And, in Settings › My library, the name of this computer, which the others show.

import { useEffect, useId, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { confirmFirst } from "../dialogs";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { FIRST, addPerson, askPeople, atWindow, changePerson, personColour, personName, readersNamed, removePerson, usePeople, type Person } from "../people";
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

function PersonLine({ person, people, here, onRemove }: { person: Person; people: readonly Person[]; here: boolean; onRemove: () => void }) {
  const { t } = useTranslation();
  const id = useId();
  const name = personName(person, t);
  const paint = (colour: string | null) => changePerson(person.id, { colour }).catch((e: unknown) => sayFailed(errorMessage(e)));
  return (
    <li>
      <div className="person-line">
        <PersonDot colour={personColour(people, person.id)} name={name} />
        <NameInPlace label={t("people.name")} value={person.name} required onSave={(name) => changePerson(person.id, { name })} />
        {here ? <span className="muted small">{t("people.here")}</span> : null}
        {person.id === FIRST ? null : (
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

/** Someone added; the first, whose marks are there already, is given a name with them when they have none. */
function AddPerson({ people, readers, onReadersChanged }: { people: readonly Person[]; readers: readonly KnownReader[]; onReadersChanged: () => void }) {
  const { t } = useTranslation();
  const [own, setOwn] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const unnamed = !people[0].name;
  const add = async (e: FormEvent) => {
    e.preventDefault();
    const who = name.trim();
    // (an e-reader that has this first name already becomes theirs: said before, as what is read
    // on it goes elsewhere from then on)
    const taken = readersNamed(readers, who);
    if (taken.length) {
      const parts = [t("people.takesReader", { name: who, readers: new Intl.ListFormat(document.documentElement.lang || "en").format(taken.map((r) => r.name || t("reader.familyOther"))) })];
      if (taken.some((r) => r.sync?.on && r.sync.shelf)) parts.push(t("people.takesShelf"));
      if (!(await confirmFirst(parts.join("\n"), { yes: t("people.add"), no: t("book.cancel") }))) return;
    }
    setBusy(true);
    try {
      if (unnamed) await changePerson(FIRST, { name: own.trim() });
      await addPerson(who);
      if (taken.length) onReadersChanged();
      setName("");
      setOwn("");
      say(t("people.added", { name: who }));
    } catch (e) {
      sayFailed(errorMessage(e));
    } finally {
      setBusy(false);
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
      <button type="submit" className="secondary" disabled={busy || !name.trim() || (unnamed && !own.trim())}>
        {t("people.add")}
      </button>
    </form>
  );
}

/** This computer's name, the system's until one is given; left empty, it is the system's again. */
export function ThisComputer() {
  const { t } = useTranslation();
  const [name, setName] = useState<string | null>(null);
  useEffect(() => {
    let gone = false;
    invoke<{ name: string }>("computer").then(
      (found) => !gone && setName(found.name),
      (e: unknown) => console.error("this computer", e),
    );
    return () => {
      gone = true;
    };
  }, []);
  if (name === null) return null;
  return (
    <section className="panel settings" aria-labelledby="t-computer">
      <h2 id="t-computer">{t("people.computer")}</h2>
      <p className="muted">{t("people.computerHint")}</p>
      <NameInPlace label={t("people.computerName")} value={name} onSave={async (typed) => setName((await invoke<{ name: string }>("set_computer_name", { name: typed })).name)} />
    </section>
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
  useEffect(() => {
    if (library) void askPeople();
  }, [library]);
  const here = atWindow(people, settings?.person);
  const remove = async (person: Person) => {
    const name = personName(person, t);
    if (!(await confirmFirst(t("people.removeConfirm", { name }), { yes: t("people.remove"), no: t("book.cancel"), danger: true }))) return;
    try {
      await removePerson(person.id);
      if (settings?.person === person.id) onSettings({ ...settings, person: null });
      say(t("people.removed", { name }));
    } catch (e) {
      sayFailed(errorMessage(e));
      void askPeople();
    }
  };
  return (
    <section className="panel settings" aria-labelledby="t-people">
      <h2 id="t-people">{t("people.title")}</h2>
      <p className="muted">{t(people.length > 1 ? "people.hint" : "people.alone")}</p>
      {people.length > 1 ? (
        <ul className="reader-colors people">
          {people.map((person) => (
            <PersonLine key={person.id} person={person} people={people} here={person.id === here.id} onRemove={() => void remove(person)} />
          ))}
        </ul>
      ) : null}
      {library ? <AddPerson people={people} readers={readers} onReadersChanged={onReadersChanged} /> : null}
    </section>
  );
}
