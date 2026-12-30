// The page an assistant's trial is seen on, over the whole window in the place of its own pages,
// which are drawn under it and hidden (`styles/23-specimen.css`), as they were. For a theme
// (`theme.ts`, `tryOn`), the page that shows everything: the menu's column, the wall, the table, a
// dialog, a menu, the buttons in each state, a message, the paper books are read on. For a layout
// (`design.ts`, `tryLayout`), the library's page as it would be (`SpecimenLibrary.tsx`).
//
// Its books are made up (`madeUpBooks.ts`), and so are its numbers: a picture of it, which goes to
// an assistant, holds nothing of the user's library. For the same reason nothing of it asks the
// Rust side for anything: its covers are drawn here, and the wall's own card is not used (it asks
// for a sharper cover by the book's number, and a made-up number is somebody's).

import { useRef, useSyncExternalStore, type CSSProperties, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { storedDesign } from "../design";
import { dropLayout, keepLayout } from "../layoutTools";
import { MADE_UP, type MadeUp } from "../madeUpBooks";
import { OVER } from "../popover";
import { barOf, type ThemeFile } from "../themes";
import { dropTried, keepTried } from "../themeTools";
import { storedTheme, themeFile, watchTrial } from "../theme";
import { keepAsked } from "../trials";
import type { WindowSettings } from "../windowSettings";
import { ConsoleStrip } from "./ConsoleStrip";
import { shelfStyle } from "./CoverGrid";
import { useDialog } from "./Dialog";
import { Logo } from "./Logo";
import { NavEntry, type NavIconName } from "./NavIcon";
import { SpecimenLibrary } from "./SpecimenLibrary";
import { TileBar } from "./TileBar";
import { layoutSaid } from "../layoutWords";

const BOOKS = MADE_UP.slice(0, 8);

const NAV: [NavIconName, string, number?][] = [
  ["home", "nav.home"],
  ["library", "nav.library", 412],
  ["series", "nav.series", 38],
  ["authors", "nav.authors", 167],
  ["tags", "nav.tags", 54],
  ["missing", "nav.missing", 9],
];

/** The window as it would be, drawn with its own classes: nothing in it can be pressed. */
function Window({ bar, title, children }: { bar: ReturnType<typeof barOf>; title: string; children: ReactNode }) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language);
  return (
    <div className="app">
      {bar === "bar" ? <TileBar /> : null}
      <div className="sidebar" inert>
        <div className="sidebar-scroll">
          <div className="brand">
            <Logo />
            <span>Armarius</span>
          </div>
          <label className="search">
            <span aria-hidden="true">⌕</span>
            <input type="search" placeholder={t("search.placeholder")} tabIndex={-1} />
          </label>
          <ul className="nav">
            {NAV.map(([icon, name, count]) => (
              <li key={icon}>
                <NavEntry rail={false} icon={icon} name={t(name)} count={count ? number.format(count) : ""} active={icon === "library"} />
              </li>
            ))}
            <li>
              <div className="nav-separator" aria-hidden="true" />
              <NavEntry rail={false} icon="organize" name={t("nav.toSort")} active={false} />
            </li>
            <li>
              <NavEntry rail={false} icon="reader" name={t("nav.reader")} active={false} disabled />
            </li>
          </ul>
        </div>
        <div className="sidebar-bottom">
          <NavEntry rail={false} icon="settings" name={t("nav.settings")} active={false} />
        </div>
      </div>

      <div className="workspace">
        {bar === "strip" ? <ConsoleStrip /> : null}
        <div className="workspace-body">
          {/* (a small window scrolls it: what it holds is inert, not the page itself) */}
          {/* eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- the keyboard scrolls it */}
          <main className="content" tabIndex={0} aria-label={title}>
            {children}
          </main>
        </div>
      </div>
    </div>
  );
}

/** Every kind of thing there is, as this theme has them. */
function Everything({ theme }: { theme: ThemeFile }) {
  const { t } = useTranslation();
  // (as `useLook.ts` says it: a furniture has its shelves, but for the screen's)
  const shelves = theme.furniture ? theme.furniture !== "screen" : storedDesign().shelves;
  const table = { gridTemplateColumns: "2.1fr 1.5fr 1.4fr 1fr" };
  const line = (book: MadeUp) => (book.series ? `${book.series} ${book.seriesIndex}` : "");
  return (
    <>
      <header className="page-head" inert>
        <div>
          <h1>{t("library.title")}</h1>
          <p className="muted">{[t("count.books", { count: 412 }), t("count.authors", { count: 167 }), t("count.series", { count: 38 })].join(" · ")}</p>
        </div>
        <div className="head-actions">
          <div className="chips" role="radiogroup">
            <button type="button" role="radio" className="chip" aria-checked="true">
              {t("library.viewWall")}
            </button>
            <button type="button" role="radio" className="chip" aria-checked="false">
              {t("library.viewTable")}
            </button>
          </div>
          <button type="button" className="chip" aria-haspopup="menu">
            {t("library.sortBy")}
          </button>
          <button type="button" className="primary">
            {t("add.button")}
          </button>
        </div>
      </header>

      <div className={shelves ? "cover-grid shelves specimen-wall" : "cover-grid specimen-wall"} inert>
        <div className="cover-row" style={shelfStyle(0) as CSSProperties}>
          {BOOKS.map((book) => (
            <button key={book.title} type="button" className="book-card" data-chosen={book.chosen || undefined}>
              <span className="cover">
                <img src={book.cover} alt="" draggable={false} />
                {book.chosen ? <span className="pick">✓</span> : null}
                {book.read ? <span className="read-mark">✓</span> : null}
              </span>
              <span className="book-title" dir="auto">
                {book.title}
              </span>
              <span className="book-sub">
                <span className="ellipsis">{line(book) || `${book.authors[0]} · ${book.pubdate!.slice(0, 4)}`}</span>
              </span>
            </button>
          ))}
        </div>

        {/* (inside the wall: on a bookcase its uprights go down to the page's foot, as in the library) */}
        <div className="specimen-rest">
          <div className="specimen-part">
            <div className="book-table">
              <div className="book-table-head" style={table}>
                {["book.formTitle", "library.sort.author", "sort.fields.series", "library.group.year"].map((label, i) => (
                  <div key={label} className="table-head-cell" aria-sort={i ? "none" : "ascending"}>
                    <button type="button" className={i === 3 ? "table-cell table-number" : "table-cell"}>
                      <span className="ellipsis">{t(label)}</span>
                      <span className="table-arrow">{i ? "" : "▲"}</span>
                    </button>
                  </div>
                ))}
              </div>
              <div className="book-table-body">
                {BOOKS.slice(1, 4).map((book) => (
                  <button key={book.title} type="button" className="book-table-row" data-chosen={book.chosen || undefined} style={table}>
                    <span className="table-cell ellipsis" dir="auto">
                      {book.title}
                    </span>
                    <span className="table-cell ellipsis" dir="auto">
                      {book.authors[0]}
                    </span>
                    <span className="table-cell ellipsis" dir="auto">
                      {line(book)}
                    </span>
                    <span className="table-cell table-number">{book.pubdate!.slice(0, 4)}</span>
                  </button>
                ))}
              </div>
            </div>
            {/* the buttons: at rest, with the keyboard on it, that cannot be pressed; a filter on, and off */}
            <div className="specimen-buttons">
              <button type="button" className="primary">
                {t("book.save")}
              </button>
              <button type="button" className="primary" disabled>
                {t("book.save")}
              </button>
              <button type="button" className="secondary">
                {t("book.edit")}
              </button>
              <button type="button" className="secondary specimen-focused">
                {t("book.edit")}
              </button>
              <button type="button" className="secondary" disabled>
                {t("book.edit")}
              </button>
              <button type="button" className="chip" aria-pressed="true">
                {t("library.read")}
              </button>
              <button type="button" className="chip" aria-pressed="false">
                {t("library.unread")}
              </button>
              <button type="button" className="link">
                {t("menu.open")}
              </button>
              <input type="checkbox" checked readOnly />
              <input type="checkbox" readOnly checked={false} />
            </div>
            <div className="toast">
              <span className="said-body">
                <span className="said-text">{t("gesture.readOne", { name: BOOKS[0].title })}</span>
                <button type="button" className="link said-next">
                  {t("gesture.undo")}
                </button>
              </span>
              <button type="button" className="toast-close">
                ×
              </button>
            </div>
          </div>

          <div className="veil specimen-veil">
            <div className="panel confirming">
              <h2>{t("editMany.open")}</h2>
              <label className="book-field">
                <span>{t("book.formTitle")}</span>
                <input type="text" value={BOOKS[2].title} readOnly />
              </label>
              <p>{t("book.saved")}</p>
              <div className="confirming-answers">
                <button type="button" className="secondary">
                  {t("book.cancel")}
                </button>
                <button type="button" className="primary">
                  {t("book.save")}
                </button>
              </div>
            </div>
          </div>

          <div className="specimen-part">
            <div className="context-menu specimen-menu">
              <div className="context-menu-title">{BOOKS[2].title}</div>
              {[
                ["menu.open", ""],
                ["book.edit", "specimen-under"],
                ["book.markRead", ""],
                ["book.remove", "danger separated"],
              ].map(([label, className]) => (
                <button key={label} type="button" className={className || undefined}>
                  <span>{t(label)}</span>
                </button>
              ))}
            </div>
            <div className="reading-stage specimen-paper" data-paper={theme.paper ?? "eink"}>
              <p dir="ltr">The tide had gone out in the night and taken the road with it.</p>
            </div>
          </div>
        </div>
      </div>
    </>
  );
}

/** What is tried, and what the user says of it. Escape gives the window back, as the button does. */
export default function Specimen({ theme, layout, onStop }: { theme: ThemeFile | null; layout: Partial<WindowSettings> | null; onStop: () => void }) {
  const { t, i18n } = useTranslation();
  const asked = useSyncExternalStore(watchTrial, keepAsked);
  const root = useRef<HTMLDivElement>(null);
  const end = theme ? dropTried : dropLayout;
  const drop = () => void end("the user dropped it");
  // (an assistant can try one thing after the other: Settings is out of reach meanwhile)
  const stop = () => {
    end("the user turned the connector off");
    onStop();
  };
  const own = themeFile(storedTheme());
  useDialog(root, { onClose: drop });
  const title = theme ? t("trial.title", { name: theme.name }) : t("trial.layoutTitle");
  const said = layout ? layoutSaid(t, i18n.language, layout) : [];
  return (
    <div
      ref={root}
      className={theme ? "specimen" : "specimen specimen-layout"}
      // (a layout is seen in the user's own look, whose wallpaper may be a picture of theirs: the page's picture goes to an assistant)
      data-plain={(!theme && !!own?.wallpaper) || undefined}
      role="dialog"
      aria-modal="true"
      aria-labelledby="specimen-title"
      aria-describedby="specimen-what"
      tabIndex={-1}
      {...OVER}
    >
      <Window bar={barOf(theme ?? own)} title={title}>
        {theme ? <Everything theme={theme} /> : <SpecimenLibrary tried={layout ?? {}} />}
      </Window>
      <div className="specimen-bar">
        <div>
          <strong id="specimen-title">{title}</strong>
          <span id="specimen-what">{t(theme ? "trial.what" : "trial.layoutWhat")}</span>
          {said.length ? (
            // (all that a press would change, what this page cannot show included)
            <ul className="specimen-said" aria-label={t("trial.layoutChanges")}>
              {said.map((one) => (
                <li key={one}>{one}</li>
              ))}
            </ul>
          ) : null}
          <span role="status">{asked ? t(theme ? "trial.asks" : "trial.layoutAsks") : null}</span>
        </div>
        <button type="button" className="link" onClick={stop}>
          {t("connector.stop")}
        </button>
        <button type="button" className="secondary" onClick={drop}>
          {t(theme ? "trial.drop" : "trial.layoutDrop")}
        </button>
        <button type="button" className="primary" onClick={() => (theme ? keepTried() : keepLayout())}>
          {t(theme ? "trial.keep" : "trial.layoutKeep")}
        </button>
      </div>
    </div>
  );
}
