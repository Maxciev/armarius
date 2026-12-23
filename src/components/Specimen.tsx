// The page that shows everything, while a theme is tried (`theme.ts`, `tryOn`): the menu's column,
// the wall, the table, a dialog, a menu, the buttons in each state, a message, the paper books are
// read on. It stands over the whole window in the place of the window's own pages, which are drawn
// under it and hidden (`styles/23-specimen.css`), as they were.
//
// Its books are made up, and so are its numbers: a picture of it, which goes to an assistant,
// holds nothing of the user's library. For the same reason nothing of it asks the Rust side for
// anything: its covers are drawn here, and the wall's own card is not used (it asks for a sharper
// cover by the book's number, and a made-up number is somebody's).

import { useRef, useSyncExternalStore, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { storedDesign } from "../design";
import { OVER } from "../popover";
import type { ThemeFile } from "../themes";
import { dropTried, keepAsked, keepTried } from "../themeTools";
import { watchTrial } from "../theme";
import { ConsoleStrip } from "./ConsoleStrip";
import { shelfStyle } from "./CoverGrid";
import { useDialog } from "./Dialog";
import { Logo } from "./Logo";
import { NavEntry, type NavIconName } from "./NavIcon";
import { TileBar } from "./TileBar";

interface MadeUp {
  title: string;
  author: string;
  series?: string;
  year: number;
  /** The cover's ground and what is drawn on it: covers of every colour, as in a library. */
  ground: string;
  mark: string;
  drawn: "sun" | "stripes" | "hills" | "rings" | "tower" | "leaf" | "grid" | "wave";
  read?: boolean;
  chosen?: boolean;
}

const BOOKS: MadeUp[] = [
  { title: "The Salt Orchard", author: "Ines Varga", series: "Tidelands 1", year: 1998, ground: "#e8dcc0", mark: "#b8432f", drawn: "sun", read: true },
  { title: "A Map of Quiet Rooms", author: "Tobias Renn", year: 2011, ground: "#1f3a5f", mark: "#e9b44c", drawn: "rings" },
  { title: "Nine Winters", author: "Oda Brekke", series: "Tidelands 2", year: 2001, ground: "#f4f3ef", mark: "#3a4a52", drawn: "hills", chosen: true },
  { title: "The Brass Meridian", author: "Callum Osei", year: 1974, ground: "#7a1f2b", mark: "#f0d9a8", drawn: "tower" },
  { title: "Low Tide, High Street", author: "Mirela Dunn", year: 2019, ground: "#f2b632", mark: "#27353b", drawn: "stripes", read: true },
  { title: "Fern and Iron", author: "Yusuf Adair", series: "The Greenwrights 3", year: 2007, ground: "#1e4a3a", mark: "#a9d18e", drawn: "leaf" },
  { title: "Signals from Below", author: "Hanne Lisk", year: 1986, ground: "#101318", mark: "#4fd0e0", drawn: "grid" },
  { title: "The Long Swell", author: "Piet Marlow", year: 1963, ground: "#c9dfe8", mark: "#1d5c86", drawn: "wave" },
];

const DRAWN: Record<MadeUp["drawn"], string> = {
  sun: '<circle cx="60" cy="94" r="28"/><path d="M0 128h120v4H0zM0 138h120v2H0z"/>',
  stripes: '<path d="M0 80h120v10H0zM0 102h120v10H0zM0 124h120v10H0z"/>',
  hills: '<path d="M0 140 38 78l24 36 20-26 38 52v40H0z"/>',
  rings: '<g fill="none" stroke-width="4"><circle cx="60" cy="96" r="12"/><circle cx="60" cy="96" r="25"/><circle cx="60" cy="96" r="38"/></g>',
  tower: '<path d="M51 72h18l6 84H45zM40 156h40v6H40z"/>',
  leaf: '<path d="M60 56c30 22 30 66 0 100-30-34-30-78 0-100z"/>',
  grid: '<g fill="none" stroke-width="1.5"><path d="M0 90h120M0 104h120M0 122h120M0 146h120M60 90 20 180M60 90v90M60 90l40 90M60 90-20 180M60 90l80 90"/></g>',
  wave: '<g fill="none" stroke-width="5"><path d="M-10 88q17-18 35 0t35 0 35 0 35 0M-10 108q17-18 35 0t35 0 35 0 35 0M-10 128q17-18 35 0t35 0 35 0 35 0"/></g>',
};

/** A cover drawn for a made-up book: its title over a plain figure. */
function coverOf({ title, author, ground, mark, drawn }: MadeUp): string {
  const words = title.split(" ");
  const lines = words.reduce<string[]>((made, word) => {
    const last = made[made.length - 1];
    if (last !== undefined && `${last} ${word}`.length <= 13) made[made.length - 1] = `${last} ${word}`;
    else made.push(word);
    return made;
  }, []);
  const text = lines.map((line, i) => `<text x="60" y="${40 + i * 14}">${line}</text>`).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 180" width="240" height="360"><rect width="120" height="180" fill="${ground}"/><g fill="${mark}" stroke="${mark}" stroke-width="0">${DRAWN[drawn]}</g><g fill="${mark}" font-family="Georgia,serif" text-anchor="middle"><g font-size="12" font-weight="700">${text}</g><text x="60" y="173" font-size="7.5">${author}</text></g></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}
const COVERS = BOOKS.map(coverOf);

const NAV: [NavIconName, string, number?][] = [
  ["home", "nav.home"],
  ["library", "nav.library", 412],
  ["series", "nav.series", 38],
  ["authors", "nav.authors", 167],
  ["tags", "nav.tags", 54],
  ["missing", "nav.missing", 9],
];

/** The window as it would be, drawn with its own classes: nothing in it can be pressed. */
function Window({ theme }: { theme: ThemeFile }) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language);
  // (as `useLook.ts` says it: a furniture has its shelves, but for the screen's)
  const shelves = theme.furniture ? theme.furniture !== "screen" : storedDesign().shelves;
  const table = { gridTemplateColumns: "2.1fr 1.5fr 1.4fr 1fr" };
  return (
    <div className="app">
      {theme.dress === "tiles" ? <TileBar /> : null}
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
            <li className="nav-separator" role="separator" />
            <li>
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
        {theme.dress === "grid" ? <ConsoleStrip /> : null}
        <div className="workspace-body">
          {/* (a small window scrolls it: what it holds is inert, not the page itself) */}
          {/* eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- the keyboard scrolls it */}
          <main className="content" tabIndex={0} aria-label={t("trial.title", { name: theme.name })}>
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
                {BOOKS.map((book, i) => (
                  <button key={book.title} type="button" className="book-card" data-chosen={book.chosen || undefined}>
                    <span className="cover">
                      <img src={COVERS[i]} alt="" draggable={false} />
                      {book.chosen ? <span className="pick">✓</span> : null}
                      {book.read ? <span className="read-mark">✓</span> : null}
                    </span>
                    <span className="book-title" dir="auto">
                      {book.title}
                    </span>
                    <span className="book-sub">
                      <span className="ellipsis">{book.series ?? `${book.author} · ${book.year}`}</span>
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
                            {book.author}
                          </span>
                          <span className="table-cell ellipsis" dir="auto">
                            {book.series ?? ""}
                          </span>
                          <span className="table-cell table-number">{book.year}</span>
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
          </main>
        </div>
      </div>
    </div>
  );
}

/** The theme tried, on everything, and what the user says of it. Escape gives the window back, as the button does. */
export default function Specimen({ theme }: { theme: ThemeFile }) {
  const { t } = useTranslation();
  const asked = useSyncExternalStore(watchTrial, keepAsked);
  const root = useRef<HTMLDivElement>(null);
  useDialog(root, { onClose: () => void dropTried("the user dropped it") });
  return (
    <div ref={root} className="specimen" role="dialog" aria-modal="true" aria-labelledby="specimen-title" aria-describedby="specimen-what" tabIndex={-1} {...OVER}>
      <Window theme={theme} />
      <div className="specimen-bar">
        <div>
          <strong id="specimen-title">{t("trial.title", { name: theme.name })}</strong>
          <span id="specimen-what">{t("trial.what")}</span>
          <span role="status">{asked ? t("trial.asks") : null}</span>
        </div>
        <button type="button" className="secondary" onClick={() => dropTried("the user dropped it")}>
          {t("trial.drop")}
        </button>
        <button type="button" className="primary" onClick={() => keepTried()}>
          {t("trial.keep")}
        </button>
      </div>
    </div>
  );
}
