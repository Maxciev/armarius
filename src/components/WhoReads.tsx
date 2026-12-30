// At the foot of the menu: who is at the window, once a library has several people
// (docs/EVERYWHERE.md, decision 8). Pressed, it offers the others.

import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { askPeople, atWindow, isShared, personColour, personName, sitDown, usePeople } from "../people";
import { dotStyle, readerInitial } from "../readers";
import type { Settings } from "../types";
import { cardBusy } from "../view";
import type { Menu } from "./ContextMenu";

/** The round of a person: their colour, and their initial. */
export function PersonDot({ colour, name }: { colour: string; name: string }) {
  return (
    <span className="person-dot" style={dotStyle(colour)} aria-hidden="true">
      {readerInitial(name)}
    </span>
  );
}

export interface WhoReadsProps {
  settings: Settings | null;
  onSettings: (settings: Settings) => void;
  setMenu: (menu: Menu) => void;
  /** Settings, where people are added and named. */
  onPeople: () => void;
}

export function WhoReads({ settings, onSettings, setMenu, onPeople }: WhoReadsProps) {
  const { t } = useTranslation();
  const people = usePeople();
  const button = useRef<HTMLButtonElement>(null);
  if (!settings || !isShared(people, settings.person)) return null;
  const here = atWindow(people, settings.person);
  const name = personName(here, t);
  const choose = async (id: string) => {
    // (a card's form holds the stars of who was there)
    if (cardBusy()) return say(t("people.busy"));
    try {
      onSettings(await sitDown(id));
    } catch (e) {
      sayFailed(errorMessage(e));
      void askPeople();
    }
  };
  const open = () => {
    const at = button.current!.getBoundingClientRect();
    setMenu({
      at: { x: at.left, y: at.top },
      title: t("people.who"),
      items: [
        // (who is there can be chosen again: it is how their marks are shown once more, should
        // another's have taken their place)
        ...people.map((person) => ({ key: person.id, label: personName(person, t), checked: person.id === here.id, onSelect: () => void choose(person.id) })),
        { key: "people", label: t("people.manage"), separated: true, onSelect: onPeople },
      ],
    });
  };
  return (
    <button ref={button} type="button" className="nav-item who-reads" aria-haspopup="menu" title={t("people.reads", { name })} onClick={open}>
      <PersonDot colour={personColour(people, here.id)} name={name} />
      <span className="sr-only">{t("people.who")}</span> <bdi className="nav-name">{name}</bdi>
    </button>
  );
}
