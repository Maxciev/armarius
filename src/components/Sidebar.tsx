// The menu's column: the search box and its tips, the pages with how many each holds, the
// shelves, what is under way, what was said, and Settings at the bottom.

import type { RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryView } from "../types";
import type { Shelf } from "../finding";
import type { Point } from "../bookList";
import { useTyped, type Typed } from "../typed";
import type { View, Page } from "../view";
import { faultActions } from "../faults";
import { Logo } from "./Logo";
import { NavIcon } from "./NavIcon";
import { SearchTips } from "./FindControls";
import { ShelvesNav } from "./Shelves";
import { UnderWay } from "./UnderWay";
import { dropProps, useDragged } from "../dragging";
import { usePlugged } from "../plugged";
import { SaidList } from "./Messages";

/** The search box: a key draws it again, and nothing else (the question listens to the words, see `asking.ts`). */
function SearchBox({ typed, searchRef, label, placeholder }: { typed: Typed; searchRef: RefObject<HTMLInputElement | null>; label: string; placeholder: string }) {
  const words = useTyped();
  return (
    <label className="search">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="M20 20l-3.5-3.5" />
      </svg>
      <span className="sr-only">{label}</span>
      <input ref={searchRef} type="search" dir="auto" placeholder={placeholder} aria-keyshortcuts="Control+F /" value={words} onChange={(e) => typed.set(e.currentTarget.value, "typed")} />
    </label>
  );
}

interface Props {
  lib: LibraryView | null;
  typed: Typed;
  searchRef: RefObject<HTMLInputElement | null>;
  /** Words put in the box by a tip. */
  onSearch: (words: string) => void;
  /** The page shown, or the one under a book's page. */
  page: Page;
  setView: (view: View) => void;
  bookCount: number;
  groupCounts: { series: number | null; authors: number | null; tags: number | null };
  shelves: Shelf[];
  onShelfMenu: (shelf: Shelf, at: Point) => void;
  missingCount: number;
  under: Parameters<typeof UnderWay>[0];
}

export function Sidebar({ lib, typed, searchRef, onSearch, page, setView, bookCount, groupCounts, shelves, onShelfMenu, missingCount, under }: Props) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language);
  // books dragged from the wall or the table: the shelves made by hand and the reader plugged in take them
  const dragged = useDragged();
  const readers = usePlugged();
  const reader = readers[0];
  return (
    <nav className={dragged ? "sidebar dropping" : "sidebar"} aria-label={t("nav.main")}>
      <div className="sidebar-scroll">
        <div className="brand">
          <Logo />
          <span>Armarius</span>
        </div>

        {lib ? <SearchBox typed={typed} searchRef={searchRef} label={t("search.label")} placeholder={t("search.placeholder")} /> : null}
        {lib ? <SearchTips onTry={onSearch} /> : null}

        <ul className="nav">
          <li>
            <button type="button" className={page.kind === "home" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "home" })} disabled={!lib}>
              <NavIcon name="home" />
              {t("nav.home")}
            </button>
          </li>
          <li>
            <button
              type="button"
              className={page.kind === "library" || (page.kind === "shelf" && page.by === "cycle") ? "nav-item active" : "nav-item"}
              onClick={() => setView({ kind: "library" })}
              disabled={!lib}
            >
              <NavIcon name="library" />
              {t("nav.library")} <span className="count">{lib ? number.format(bookCount) : ""}</span>
            </button>
          </li>
          <li>
            <button type="button" className={page.kind === "series" || page.kind === "serie" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "series" })} disabled={!lib}>
              <NavIcon name="series" />
              {t("nav.series")} <span className="count">{lib ? number.format(groupCounts.series ?? 0) : ""}</span>
            </button>
          </li>
          <li>
            <button
              type="button"
              className={page.kind === "authors" || (page.kind === "shelf" && page.by === "author") ? "nav-item active" : "nav-item"}
              onClick={() => setView({ kind: "authors" })}
              disabled={!lib}
            >
              <NavIcon name="authors" />
              {t("nav.authors")} <span className="count">{lib ? number.format(groupCounts.authors ?? 0) : ""}</span>
            </button>
          </li>
          <li>
            <button type="button" className={page.kind === "tags" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "tags" })} disabled={!lib}>
              <NavIcon name="tags" />
              {t("nav.tags")} <span className="count">{lib ? number.format(groupCounts.tags ?? 0) : ""}</span>
            </button>
          </li>
          <ShelvesNav
            shelves={shelves}
            active={page.kind === "shelves" ? "all" : page.kind === "userShelf" ? page.id : null}
            onAll={() => setView({ kind: "shelves" })}
            onOpen={(id) => setView({ kind: "userShelf", id })}
            onMenu={onShelfMenu}
            // (a smart shelf takes no book: not marked, it says why when they are let go on it)
            dropOn={(shelf) => dropProps(dragged, { kind: "shelf", shelf: shelf.id }, !shelf.search)}
            dropOnAll={shelves.some((shelf) => !shelf.search) ? dropProps(dragged, { kind: "shelves" }) : undefined}
          />
          <li>
            <button type="button" className={page.kind === "missing" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "missing" })} disabled={!lib}>
              <NavIcon name="missing" />
              {t("nav.missing")} <span className="count">{lib && missingCount ? number.format(missingCount) : ""}</span>
            </button>
          </li>
          <li className="nav-separator" role="separator" />
          <li>
            <button type="button" className={page.kind === "sort" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "sort" })}>
              <NavIcon name="organize" />
              {t("nav.toSort")}
            </button>
          </li>
          <li>
            <button
              type="button"
              className={page.kind === "reader" ? "nav-item active" : "nav-item"}
              onClick={() => setView({ kind: "reader" })}
              disabled={!lib}
              {...(reader ? dropProps(dragged, { kind: "reader", reader }) : {})}
            >
              <NavIcon name="reader" />
              {t("nav.reader")}
            </button>
          </li>
        </ul>
      </div>
      <UnderWay {...under} />
      <div className="sidebar-bottom">
        <SaidList actions={faultActions(t)} />
        {/* settings sit at the bottom left, where people look for them */}
        <button type="button" className={page.kind === "settings" ? "nav-item settings-entry active" : "nav-item settings-entry"} onClick={() => setView({ kind: "settings" })}>
          <span className="settings-label">
            <NavIcon name="settings" />
            {t("nav.settings")}
          </span>
        </button>
      </div>
    </nav>
  );
}
