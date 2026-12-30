// The people of a library (docs/EVERYWHERE.md, decisions 6 to 10): who they are, and who is at the
// window of this computer. The Rust side answers every question for that person; here is only who
// they can be, with their name and colour. With one person, nothing of it is shown.

import { useEffect, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { TFunction } from "i18next";
import { normalize } from "./library";
import { READER_COLORS, type KnownReader } from "./readers";
import type { Settings } from "./types";

export interface Person {
  id: string;
  /** Empty for the first, until they are given one. */
  name: string;
  /** "#rrggbb", or null: the app gives one. */
  colour: string | null;
}

/** The library's first person, whose marks are on the cards. */
export const FIRST = "first";

const ALONE: readonly Person[] = [{ id: FIRST, name: "", colour: null }];
let people = ALONE;
/** Whether the list is not there, or cannot be read: who the others are is not known then. */
let away = false;
const watchers = new Set<() => void>();
const put = (next: readonly Person[], isAway = false) => {
  if (isAway === away && JSON.stringify(next) === JSON.stringify(people)) return;
  [people, away] = [next, isAway];
  for (const watch of watchers) watch();
};
const watching = (watch: () => void) => {
  watchers.add(watch);
  return () => void watchers.delete(watch);
};

/** The people of the library, its first before the others. */
export const usePeople = (): readonly Person[] => useSyncExternalStore(watching, () => people);
/** Whether the list of them is away. */
export const usePeopleAway = (): boolean => useSyncExternalStore(watching, () => away);

/** Asks who they are again. When it cannot be known, those last seen stay, and Settings says it. */
export const askPeople = () =>
  invoke<Person[]>("people").then(
    (found) => put(found),
    (e: unknown) => {
      console.error("the people", e);
      if ((e as { code?: string } | null)?.code === "peopleUnreadable") put(people, true);
    },
  );

/**
 * Keeps the list: asked with the library, again when the whole of it changed, and when the window
 * is come back to, as another computer may have added someone meanwhile.
 */
export function useAskPeople(folder: string | null) {
  useEffect(() => {
    if (!folder) return put(ALONE);
    void askPeople();
    const listening = [listen<{ whole?: boolean } | null>("library-changed", ({ payload }) => void (payload?.whole && askPeople())), listen("people-changed", () => void askPeople())];
    const back = () => void askPeople();
    window.addEventListener("focus", back);
    return () => {
      window.removeEventListener("focus", back);
      for (const one of listening) void one.then((stop) => stop());
    };
  }, [folder]);
}

const changed = async (cmd: string, args: Record<string, unknown>) => {
  put(await invoke<Person[]>(cmd, args));
  return people;
};
/** Adds someone: their identity. */
export const addPerson = async (name: string) => (await changed("person_add", { name })).find((person) => sameName(person.name, name))?.id;
export const changePerson = (id: string, change: { name?: string; colour?: string | null }) => changed("person_change", { id, change });
export const removePerson = (id: string) => changed("person_remove", { id });
/** How many people have something in the library's folder and are not in the list; none when it cannot be known now. */
export const askLeftOut = () => invoke<number>("people_left_out").catch(() => 0);
/** Begins the list again, the one there was being lost for good; one that is there is given those it does not name. */
export const beginAgain = (lost: boolean) => changed("people_begin_again", { lost });
/** Says whose an e-reader is. */
export const giveReader = (key: string, person: string) => invoke("reader_set_person", { key, person });
/** Says who is at the window; the Rust side then sends `library-changed`, whole. */
export const sitDown = (id: string) => invoke<Settings>("set_person", { id: id === FIRST ? null : id });

/** Who is at the window, `person` being what the settings say; the first when they are not in the library. */
export const atWindow = (all: readonly Person[], person: string | null | undefined): Person => all.find((p) => p.id === (person ?? FIRST)) ?? all[0];

/** Whether there is someone to choose: another person, or one the settings name who is no longer there. */
export const isShared = (all: readonly Person[], person: string | null | undefined): boolean => all.length > 1 || (!!person && !all.some((p) => p.id === person));

export const personName = (person: Person, t: TFunction): string => person.name || t(person.id === FIRST ? "people.unnamed" : "people.noName");

/** Their colour: the one chosen, else the one of their place in the list. */
export const personColour = (all: readonly Person[], id: string): string => {
  const at = all.findIndex((p) => p.id === id);
  return all[at]?.colour ?? READER_COLORS[Math.max(at, 0) % READER_COLORS.length];
};

export const sameName = (a: string, b: string) => !!normalize(a) && normalize(a) === normalize(b);

/** Whether an e-reader given to this person changes the shelf it syncs by the network: books may leave it then. */
export const takesShelf = (all: readonly Person[], reader: KnownReader, person: string) => !!person && person !== ownerOf(all, reader) && !!reader.sync?.on && !!reader.sync.shelf;

/** Whose an e-reader is, as the Rust side says it. Null: nobody's, or someone's who is no longer there. */
export function ownerOf(all: readonly Person[], reader: Pick<KnownReader, "person" | "nobodys">): string | null {
  if (reader.nobodys) return null;
  const person = reader.person ?? FIRST;
  return all.some((p) => p.id === person) ? person : null;
}
