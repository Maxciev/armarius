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
const watchers = new Set<() => void>();
const put = (next: readonly Person[]) => {
  if (JSON.stringify(next) === JSON.stringify(people)) return;
  people = next;
  for (const watch of watchers) watch();
};

/** The people of the library, its first before the others. */
export function usePeople(): readonly Person[] {
  return useSyncExternalStore(
    (watch) => {
      watchers.add(watch);
      return () => void watchers.delete(watch);
    },
    () => people,
  );
}

/** Asks who they are again. (What fails is said where they are shown: Settings asks too.) */
export const askPeople = () => invoke<Person[]>("people").then(put, (e: unknown) => console.error("the people", e));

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

const changed = async (cmd: string, args: Record<string, unknown>) => put(await invoke<Person[]>(cmd, args));
export const addPerson = (name: string) => changed("person_add", { name });
export const changePerson = (id: string, change: { name?: string; colour?: string | null }) => changed("person_change", { id, change });
export const removePerson = (id: string) => changed("person_remove", { id });
/** Says who is at the window; the Rust side then sends `library-changed`, whole. */
export const sitDown = (id: string) => invoke<Settings>("set_person", { id: id === FIRST ? null : id });

/** Who is at the window, `person` being what the settings say; the first when they are not in the library. */
export const atWindow = (all: readonly Person[], person: string | null | undefined): Person => all.find((p) => p.id === (person ?? FIRST)) ?? all[0];

/** Whether there is someone to choose: another person, or one the settings name who is no longer there. */
export const isShared = (all: readonly Person[], person: string | null | undefined): boolean => all.length > 1 || (!!person && !all.some((p) => p.id === person));

export const personName = (person: Person, t: TFunction): string => person.name || t("people.unnamed");

/** Their colour: the one chosen, else the one of their place in the list. */
export const personColour = (all: readonly Person[], id: string): string => {
  const at = all.findIndex((p) => p.id === id);
  return all[at]?.colour ?? READER_COLORS[Math.max(at, 0) % READER_COLORS.length];
};

const sameName = (a: string, b: string) => !!normalize(a) && normalize(a) === normalize(b);

/** The e-readers whose first name is this one, and that were given to nobody: they become the person's who has it. */
export const readersNamed = (readers: readonly KnownReader[], name: string): KnownReader[] => readers.filter((r) => !r.person && !!r.owner && sameName(r.owner, name));

/**
 * Whose an e-reader is, as the Rust side sees it (`people::of_reader`): the person it was given to,
 * else the one who has its first name, else the first. Null: someone who is no longer there.
 */
export function ownerOf(all: readonly Person[], reader: Pick<KnownReader, "person" | "owner">): string | null {
  if (reader.person) return all.some((p) => p.id === reader.person) ? reader.person : null;
  return all.find((p) => sameName(p.name, reader.owner ?? ""))?.id ?? FIRST;
}
