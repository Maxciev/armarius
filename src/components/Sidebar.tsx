// The menu's column: the search box and its tips, the pages with how many each holds, the
// shelves, what is under way, what was said, and Settings at the bottom. In a narrow window it is
// its icons alone, and opens over the page when asked (see `narrow.ts`). In a window as narrow as a
// hand it is a bar under the page: the pages gone to most, the search, and "Menu", which opens the
// column as a sheet over the page.

import { useRef, useState, useSyncExternalStore, type ButtonHTMLAttributes, type FocusEvent, type KeyboardEvent, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryView } from "../types";
import type { Shelf } from "../finding";
import type { Point } from "../bookList";
import { useTyped, type Typed } from "../typed";
import type { View, Page } from "../view";
import { faultActions } from "../faults";
import { Logo } from "./Logo";
import { NavEntry, NavIcon, type NavIconName } from "./NavIcon";
import { SearchTips } from "./FindControls";
import { ShelvesNav } from "./Shelves";
import { UnderWay } from "./UnderWay";
import { dropProps, useDragged } from "../dragging";
import { onMac } from "../mac";
import { usePlugged } from "../plugged";
import { SaidList } from "./Messages";
import { useDismiss } from "../popover";
import { useSaid } from "../messages";
import { RailContext, useHand, useMoreShown, useRail } from "../narrow";
import { onPhone } from "../phone";
import { columnShown, otherShade, turnColumn, watchColumn, type Theme } from "../theme";
import { lookName } from "./Looks";
import { WhoReads, type WhoReadsProps } from "./WhoReads";

/** The search box: a key draws it again, and nothing else (the question listens to the words, see `asking.ts`). */
function SearchBox({ typed, searchRef, label, placeholder, onFocus }: { typed: Typed; searchRef: RefObject<HTMLInputElement | null>; label: string; placeholder: string; onFocus: () => void }) {
  const words = useTyped();
  return (
    // (in the narrow column, its sign alone: marked while words are in it)
    <label className={words.trim() ? "search searching" : "search"}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="M20 20l-3.5-3.5" />
      </svg>
      <span className="sr-only">{label}</span>
      <input
        ref={searchRef}
        type="search"
        spellCheck={false}
        dir="auto"
        placeholder={placeholder}
        aria-keyshortcuts={onMac() ? "Meta+F /" : "Control+F /"}
        value={words}
        onFocus={onFocus}
        onChange={(e) => typed.set(e.currentTarget.value, "typed")}
      />
    </label>
  );
}

/** In a theme that has its column light and dark (`themes.ts`, `darkColumn`): from one to the other. */
function ColumnShade() {
  const { t } = useTranslation();
  const shown = useSyncExternalStore(watchColumn, columnShown);
  if (!shown) return null;
  return (
    <button type="button" className="nav-item column-shade" aria-pressed={shown === "dark"} aria-label={t("theme.darkColumn")} title={t("theme.darkColumn")} onClick={turnColumn}>
      <NavIcon name="column" />
    </button>
  );
}

/** In a theme that is light and dark (`theme.ts`, `PAIRS`): to the other, which the button names. */
function ThemeShade({ theme, onTheme }: { theme: Theme; onTheme: (theme: Theme) => void }) {
  const { t } = useTranslation();
  const other = otherShade(theme);
  if (!other) return null;
  return (
    <button type="button" className="nav-item column-shade" aria-label={lookName(t, other)} title={lookName(t, other)} onClick={() => onTheme(other)}>
      <NavIcon name="column" />
    </button>
  );
}

/** One entry of the bar of a window in a hand: its sign over its name. */
function HandEntry({ icon, name, active = false, ...button }: { icon: NavIconName; name: string; active?: boolean } & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "name">) {
  return (
    <button type="button" className={active ? "hand-entry active" : "hand-entry"} data-hand={icon} aria-current={active ? "page" : undefined} {...button}>
      <NavIcon name={icon} />
      <span className="hand-name">{name}</span>
    </button>
  );
}

/** "Menu", in that bar: opens the column over the page and closes it, with the messages not seen yet counted on it. */
function HandMenu({ open, onClick }: { open: boolean; onClick: () => void }) {
  const { t } = useTranslation();
  const { unseen } = useSaid();
  return (
    <button type="button" className={open ? "hand-entry hand-menu active" : "hand-entry hand-menu"} data-hand="menu" aria-expanded={open} onClick={onClick}>
      <NavIcon name="menu" />
      <span className="hand-name">{t("nav.menu")}</span>
      {unseen && !open ? (
        <span className="said-unseen" title={t("said.unseen", { n: unseen })}>
          <span aria-hidden="true">{unseen}</span>
          <span className="sr-only">{t("said.unseen", { n: unseen })}</span>
        </span>
      ) : null}
    </button>
  );
}

interface Props {
  lib: LibraryView | null;
  typed: Typed;
  searchRef: RefObject<HTMLInputElement | null>;
  /** Words put in the box by a tip. */
  onSearch: (words: string) => void;
  /** The page shown, or the one under a book's page; nothing while a book is read: its tab says where one is. */
  page: Page | null;
  setView: (view: View) => void;
  bookCount: number;
  groupCounts: { series: number | null; authors: number | null; tags: number | null };
  shelves: Shelf[];
  onShelfMenu: (shelf: Shelf, at: Point) => void;
  missingCount: number;
  under: Parameters<typeof UnderWay>[0];
  theme: Theme;
  onTheme: (theme: Theme) => void;
  who: WhoReadsProps;
}

export function Sidebar({ lib, typed, searchRef, onSearch, page, setView: goTo, bookCount, groupCounts, shelves, onShelfMenu, missingCount, under, theme, onTheme, who }: Props) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language);
  // books dragged from the wall or the table: the shelves made by hand and the reader plugged in take them
  const dragged = useDragged();
  const readers = usePlugged();
  const reader = readers[0];
  // a narrow window: the column is its icons, and opens over the page when asked
  const hand = useHand();
  const narrow = useRail() && !hand;
  const [opened, setOpened] = useState<"column" | "search" | null>(null);
  const open = (narrow || hand) && opened === "column";
  const rail = narrow && !open;
  // in a hand, words being typed: the box takes the bar's place, the books that answer over it
  const typing = hand && opened === "search";
  const nav = useRef<HTMLElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  useMoreShown(scroller);
  const close = () => setOpened(null);
  useDismiss(open, close, nav);
  // a page chosen: the column opened over the page gives it back
  const setView = (view: View) => {
    close();
    goTo(view);
  };
  // the focus gone elsewhere (a click on the page, Tab past Settings): the same
  const left = (e: FocusEvent<HTMLElement>) => {
    if ((open || typing) && !nav.current?.contains(e.relatedTarget as Node | null)) close();
  };
  const escape = (e: KeyboardEvent<HTMLElement>) => {
    // (the keyboard of a phone: Enter puts it away, and leaves the books found)
    if (typing && e.key === "Enter") (e.target as HTMLElement).blur();
    if ((open || typing) && e.key === "Escape") {
      // (not the page's Escape too, which would let go of the books chosen)
      e.stopPropagation();
      if (typing) (e.target as HTMLElement).blur();
      close();
    }
  };
  const count = (n: number | null | undefined) => (lib ? number.format(n ?? 0) : "");
  const className = ["sidebar", dragged ? "dropping" : "", narrow ? "rail" : "", hand ? "hand" : "", open ? "open" : "", typing ? "typing" : ""].filter(Boolean).join(" ");
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Escape closes the column opened over the page, from whichever of its controls has the focus
    <nav ref={nav} className={className} aria-label={t("nav.main")} onBlur={left} onKeyDown={escape}>
      <RailContext.Provider value={rail}>
        <div ref={scroller} className="sidebar-scroll">
          {narrow ? (
            // the narrow column's head opens it over the page, and closes it
            <button
              type="button"
              className="brand brand-button"
              aria-expanded={open}
              aria-label={t("nav.main")}
              title={rail ? t("nav.main") : undefined}
              onClick={() => setOpened(open ? null : "column")}
            >
              <Logo />
              <span className="nav-name">Armarius</span>
            </button>
          ) : (
            <div className="brand">
              <Logo />
              <span>Armarius</span>
            </div>
          )}

          {lib ? (
            <SearchBox typed={typed} searchRef={searchRef} label={t("search.label")} placeholder={t("search.placeholder")} onFocus={() => (narrow || hand) && setOpened(hand ? "search" : "column")} />
          ) : null}
          {lib && !rail && (!hand || open) ? <SearchTips onTry={onSearch} /> : null}

          <ul className="nav">
            <li>
              <NavEntry rail={rail} icon="home" name={t("nav.home")} active={page?.kind === "home"} onClick={() => setView({ kind: "home" })} disabled={!lib} />
            </li>
            <li>
              <NavEntry
                rail={rail}
                icon="library"
                name={t("nav.library")}
                count={count(bookCount)}
                active={page?.kind === "library" || (page?.kind === "shelf" && page.by === "cycle")}
                onClick={() => setView({ kind: "library" })}
                disabled={!lib}
              />
            </li>
            <li>
              <NavEntry
                rail={rail}
                icon="series"
                name={t("nav.series")}
                count={count(groupCounts.series)}
                active={page?.kind === "series" || page?.kind === "serie"}
                onClick={() => setView({ kind: "series" })}
                disabled={!lib}
              />
            </li>
            <li>
              <NavEntry
                rail={rail}
                icon="authors"
                name={t("nav.authors")}
                count={count(groupCounts.authors)}
                active={page?.kind === "authors" || (page?.kind === "shelf" && page.by === "author")}
                onClick={() => setView({ kind: "authors" })}
                disabled={!lib}
              />
            </li>
            <li>
              <NavEntry rail={rail} icon="tags" name={t("nav.tags")} count={count(groupCounts.tags)} active={page?.kind === "tags"} onClick={() => setView({ kind: "tags" })} disabled={!lib} />
            </li>
            <li>
              <NavEntry rail={rail} icon="text" name={t("text.title")} active={page?.kind === "text"} onClick={() => setView({ kind: "text" })} disabled={!lib} />
            </li>
            <li>
              <NavEntry rail={rail} icon="myReading" name={t("readingLife.title")} active={page?.kind === "myReading"} onClick={() => setView({ kind: "myReading" })} disabled={!lib} />
            </li>
            <ShelvesNav
              shelves={shelves}
              active={page?.kind === "shelves" ? "all" : page?.kind === "userShelf" ? page.id : null}
              onAll={() => setView({ kind: "shelves" })}
              onOpen={(id) => setView({ kind: "userShelf", id })}
              onMenu={onShelfMenu}
              disabled={!lib}
              // (a smart shelf takes no book: not marked, it says why when they are let go on it)
              dropOn={(shelf) => dropProps(dragged, { kind: "shelf", shelf: shelf.id }, !shelf.search)}
              dropOnAll={shelves.some((shelf) => !shelf.search) ? dropProps(dragged, { kind: "shelves" }) : undefined}
            />
            <li>
              <NavEntry
                rail={rail}
                icon="missing"
                name={t("nav.missing")}
                count={lib && missingCount ? number.format(missingCount) : ""}
                active={page?.kind === "missing"}
                onClick={() => setView({ kind: "missing" })}
                disabled={!lib}
              />
            </li>
            <li>
              <div className="nav-separator" aria-hidden="true" />
              <NavEntry rail={rail} icon="organize" name={t("nav.toSort")} active={page?.kind === "sort"} onClick={() => setView({ kind: "sort" })} disabled={!lib} />
            </li>
            {/* (a phone has no cable to an e-reader; those written to by mail are in Settings) */}
            {onPhone() ? null : (
              <li>
                <NavEntry
                  rail={rail}
                  icon="reader"
                  name={t("nav.reader")}
                  active={page?.kind === "reader"}
                  onClick={() => setView({ kind: "reader" })}
                  disabled={!lib}
                  {...(reader ? dropProps(dragged, { kind: "reader", reader }) : {})}
                />
              </li>
            )}
          </ul>
        </div>
        {/* (in the narrow column what is under way is its bars alone: a click shows the rest) */}
        <UnderWay
          {...under}
          onAssistant={() => {
            close();
            under.onAssistant();
          }}
          onShowAll={rail || (hand && !open) ? () => setOpened("column") : undefined}
        />
        <div className="sidebar-bottom">
          <SaidList actions={faultActions(t)} />
          {lib ? <WhoReads {...who} /> : null}
          {/* settings sit at the bottom left, where people look for them */}
          <div className="settings-row">
            <NavEntry rail={rail} icon="settings" name={t("nav.settings")} className="nav-item settings-entry" active={page?.kind === "settings"} onClick={() => setView({ kind: "settings" })} />
            <ThemeShade theme={theme} onTheme={onTheme} />
            <ColumnShade />
          </div>
        </div>
        {hand ? (
          <div className="hand-bar">
            <HandEntry icon="home" name={t("nav.home")} active={!open && page?.kind === "home"} onClick={() => setView({ kind: "home" })} disabled={!lib} />
            <HandEntry
              icon="library"
              name={t("nav.library")}
              active={!open && (page?.kind === "library" || (page?.kind === "shelf" && page.by === "cycle"))}
              onClick={() => setView({ kind: "library" })}
              disabled={!lib}
            />
            {/* (the box is there, out of sight: the focus given in the press itself is what brings a phone's keyboard) */}
            <HandEntry icon="search" name={t("search.label")} onClick={() => searchRef.current?.focus()} disabled={!lib} />
            <HandEntry icon="series" name={t("nav.series")} active={!open && (page?.kind === "series" || page?.kind === "serie")} onClick={() => setView({ kind: "series" })} disabled={!lib} />
            <HandMenu open={open} onClick={() => setOpened(open ? null : "column")} />
          </div>
        ) : null}
      </RailContext.Provider>
    </nav>
  );
}
