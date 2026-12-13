// What the Tags page (`components/TagsPage.tsx`) takes from the rest of the window: a tag opened.
//
// A tag's page is the Library's wall with that tag as its filter (session 36 of the audit), not a
// page of its own: the wall, its order, "Group by", the table and the bar of the books chosen are
// there already, and a tag's books are what the filter "Tags" has always asked of the index.

import { useCallback, useContext } from "react";
import { tidy, type Filters } from "./finding";
import { TypedContext } from "./typed";
import type { View } from "./view";

/** What the Library page holds that a tag opened sets (see `useLibraryPage.ts`). */
export interface TagOpening {
  setFilters: (filters: Filters) => void;
  setFromShelf: (id: string | null) => void;
}

/**
 * Opens a tag: the Library, its search box emptied and its filters those of the tag alone (a
 * language or "read" set before would hide some of its books, and the count would not be the
 * card's). "Back" comes back to the Tags page.
 */
export function useTagOpening(library: TagOpening, setView: (view: View) => void): (name: string) => void {
  const typed = useContext(TypedContext);
  const { setFilters, setFromShelf } = library;
  return useCallback(
    (name: string) => {
      typed.set("");
      setFilters(tidy({ tags: [name] }));
      setFromShelf(null);
      setView({ kind: "library" });
    },
    [typed, setFilters, setFromShelf, setView],
  );
}
