// The window's pages, as the routing of `App.tsx` knows them, and what "back" keeps of each.

import type { TFunction } from "i18next";
import type { Shelf } from "./finding";
import type { ShelfBy } from "./library";
import type { Stop as TrailStop } from "./stop";
import { onPhone } from "./phone";

export type View =
  /** The home page: the books being read, those added lately, new volumes of one's series, books to organize. */
  | { kind: "home" }
  | { kind: "library" }
  | { kind: "series" }
  | { kind: "authors" }
  /** The tags, each with its books (a tag opened is the Library filtered on it). */
  | { kind: "tags" }
  /** Words looked for inside the books themselves (docs/TEXT.md). */
  | { kind: "text" }
  | { kind: "serie"; name: string; cycle?: string }
  /** The books of one author, or of one cycle that belongs to no series. */
  | { kind: "shelf"; by: ShelfBy; name: string }
  /** The shelves the user made (by hand, or a search kept), and the page of one of them. */
  | { kind: "shelves" }
  | { kind: "userShelf"; id: string }
  /** "My reading": a year of what was read, and the goals (docs/READING-LIFE.md). */
  | { kind: "myReading" }
  | { kind: "missing" }
  | { kind: "sort" }
  | { kind: "reader" }
  /** Settings, one part at a time (Look when none is asked for); `at`: what of the part is brought in sight. */
  | { kind: "settings"; part?: SettingsPart; at?: "mail" | "dictionary" }
  | { kind: "book"; id: number; back: View };

/** The parts of Settings, in the order of its list. */
export const SETTINGS_PARTS = ["look", "library", "readers", "people", "sources", "language", "assistant", "sharing", "about"] as const;
export type SettingsPart = (typeof SETTINGS_PARTS)[number];

/** The parts there are here: on a phone, neither an assistant's door nor the library given to the house, which are a computer's. */
export const settingsParts = (): readonly SettingsPart[] => (onPhone() ? SETTINGS_PARTS.filter((part) => part !== "assistant" && part !== "sharing") : SETTINGS_PARTS);

/** A page under a book's page: every page but a book's. */
export type Page = Exclude<View, { kind: "book" }>;

/** What a page is called; `own` when the name is the user's (a series, an author, a shelf), not Armarius's. */
export interface PageName {
  name: string;
  own?: boolean;
}

/** The name of a page, as the menu has it; a series', an author's or a shelf's page has the name of what it shows. */
export function pageName(t: TFunction, page: Page, shelves: readonly Pick<Shelf, "id" | "name">[]): PageName {
  switch (page.kind) {
    case "home":
      return { name: t("nav.home") };
    case "library":
      return { name: t("nav.library") };
    case "series":
      return { name: t("nav.series") };
    case "authors":
      return { name: t("nav.authors") };
    case "tags":
      return { name: t("nav.tags") };
    case "text":
      return { name: t("text.title") };
    case "serie":
    case "shelf":
      return { name: page.name, own: true };
    case "shelves":
      return { name: t("shelves.title") };
    case "userShelf": {
      const shelf = shelves.find((one) => one.id === page.id);
      return shelf ? { name: shelf.name, own: true } : { name: t("shelves.title") };
    }
    case "myReading":
      return { name: t("readingLife.title") };
    case "missing":
      return { name: t("nav.missing") };
    case "sort":
      return { name: t("nav.toSort") };
    case "reader":
      return { name: t("nav.reader") };
    case "settings":
      return { name: t("nav.settings") };
  }
}

/** A page as it was left: what "back" and "forward" bring again (see `stop.ts`). */
export type Stop = TrailStop<View>;

/** Two views of the same page have the same key. */
export function viewKey(view: View): string {
  return [
    view.kind,
    view.kind === "settings" ? (view.part ?? "look") : "",
    "id" in view ? view.id : "",
    "by" in view ? view.by : "",
    "name" in view ? view.name : "",
    "cycle" in view ? (view.cycle ?? "") : "",
  ].join("|");
}

/** True while a book's card is being typed in, or its covers chosen: nothing may close its page. */
export function cardBusy(): boolean {
  return !!document.querySelector(".book-layer form, .book-layer .book-covers");
}
