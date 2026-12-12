import { useRef, useState, type MouseEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { KnownReader } from "../readers";
import { sayPut, shelfToUpdate, type Shelf, type ShelfSearch, type Shelves } from "../finding";
import { say } from "../messages";
import { sayWhereItWent } from "../libraryBin";
import { confirmFirst } from "../dialogs";
import { OVER, useDismiss } from "../popover";
import { ActiveFilters } from "./FindControls";
import { menuPoint, type Point } from "../bookList";

/** A right click (or the menu key) on a shelf's name: its menu. */
export type ShelfMenuOpener = (shelf: Shelf, at: Point) => void;

/** What a shelf's name takes to open its menu, when it has one. */
function menuOn(shelf: Shelf, onMenu?: ShelfMenuOpener) {
  return onMenu
    ? (e: MouseEvent<HTMLElement>) => {
        e.preventDefault();
        onMenu(shelf, menuPoint(e));
      }
    : undefined;
}

/** A name typed for a shelf (a new one, or one renamed). */
function NameForm({ initial = "", action, onName, onCancel, focus = true }: { initial?: string; action: string; onName: (name: string) => void; onCancel?: () => void; focus?: boolean }) {
  const { t } = useTranslation();
  const [name, setName] = useState(initial);
  return (
    <form
      className="shelf-name"
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) onName(name.trim());
      }}
    >
      {/* eslint-disable-next-line jsx-a11y/no-autofocus -- only when the field opens at the user's own gesture (`focus`) */}
      <input type="text" dir="auto" value={name} maxLength={80} placeholder={t("shelves.name")} aria-label={t("shelves.name")} autoFocus={focus} onChange={(e) => setName(e.currentTarget.value)} />
      <button type="submit" className="secondary" disabled={!name.trim()}>
        {action}
      </button>
      {onCancel ? (
        <button type="button" className="link small" onClick={onCancel}>
          {t("book.cancel")}
        </button>
      ) : null}
    </form>
  );
}

/** The small sign of a smart shelf, read aloud as what it is. */
function SmartMark() {
  const { t } = useTranslation();
  return (
    <span className="shelf-smart" title={t("shelves.smart")} aria-label={t("shelves.smart")} role="img">
      ✦
    </span>
  );
}

interface NavProps {
  shelves: Shelf[];
  /** "all": the page of every shelf; an id: the page of one shelf. */
  active: string | null;
  onAll: () => void;
  onOpen: (id: string) => void;
  onMenu?: ShelfMenuOpener;
  /** What a pinned shelf takes to be a place to drop books on, while books are dragged (see `dragging.ts`). */
  dropOn?: (shelf: Shelf) => object;
}

/** In the menu: "Shelves", and under it the shelves pinned there. */
export function ShelvesNav({ shelves, active, onAll, onOpen, onMenu, dropOn }: NavProps) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language);
  const pinned = shelves.filter((s) => s.pinned);
  return (
    <>
      <li>
        <button type="button" className={active === "all" || (active !== null && !pinned.some((s) => s.id === active)) ? "nav-item active" : "nav-item"} onClick={onAll}>
          {t("shelves.title")} <span className="count">{shelves.length ? number.format(shelves.length) : ""}</span>
        </button>
      </li>
      {pinned.map((shelf) => (
        <li key={shelf.id}>
          <button
            type="button"
            className={active === shelf.id ? "nav-item nav-shelf active" : "nav-item nav-shelf"}
            onClick={() => onOpen(shelf.id)}
            onContextMenu={menuOn(shelf, onMenu)}
            title={shelf.name}
            {...dropOn?.(shelf)}
          >
            <bdi>{shelf.name}</bdi> <span className="count">{number.format(shelf.books.length)}</span>
          </button>
        </li>
      ))}
    </>
  );
}

interface ListProps {
  shelves: Shelves;
  onOpen: (id: string) => void;
  onMenu?: ShelfMenuOpener;
}

/** Every shelf of the library: open one, show it in the menu or not, make one, delete one. */
export function ShelvesPage({ shelves, onOpen, onMenu }: ListProps) {
  const { t } = useTranslation();
  // (the form is made again once a shelf is created: its box is emptied)
  const [made, setMade] = useState(0);
  const remove = async (shelf: Shelf) => {
    if (!(await confirmFirst(t("shelves.removeConfirm", { name: shelf.name })))) return;
    const gone = await shelves.remove(shelf.id);
    if (gone === "systemBin") say(t("shelves.removed", { name: shelf.name }));
    sayWhereItWent(gone, { shelf: shelf.name });
  };
  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("shelves.title")}</h1>
          <p className="muted">{t("shelves.intro")}</p>
        </div>
      </header>
      <NameForm
        key={made}
        focus={false}
        action={t("shelves.create")}
        onName={async (name) => {
          const shelf = await shelves.create(name, null, []);
          if (shelf) {
            setMade((n) => n + 1);
            say(t("shelves.kept", { name: shelf.name }));
          }
        }}
      />
      {shelves.list.length ? (
        <ul className="shelf-list">
          {shelves.list.map((shelf) => (
            <li key={shelf.id}>
              <button type="button" className="link shelf-open" onClick={() => onOpen(shelf.id)} onContextMenu={menuOn(shelf, onMenu)}>
                <bdi>{shelf.name}</bdi>
              </button>
              {shelf.search ? <SmartMark /> : null}
              <span className="muted">{t("count.books", { count: shelf.books.length })}</span>
              <span className="shelf-actions">
                <button type="button" className="chip chip-small" aria-pressed={shelf.pinned} onClick={() => shelves.change(shelf.id, { pinned: !shelf.pinned })}>
                  {t("shelves.pinned")}
                </button>
                <button type="button" className="link small" onClick={() => remove(shelf)}>
                  {t("shelves.remove")}
                </button>
              </span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="muted">{t("shelves.empty")}</p>
      )}
      <p className="muted small">{t("shelves.smartHow")}</p>
    </>
  );
}

interface PageProps {
  shelf: Shelf;
  shelves: Shelves;
  readers: KnownReader[];
  /** How many of its books the library holds now. */
  count: number;
  /** The controls of the list (wall or table, order), drawn by the window. */
  controls: ReactNode;
  onBack: () => void;
  /** A smart shelf: opens its search in the library, to change it. */
  onOpenSearch: () => void;
  onRemoved: (name: string) => void;
  /** Its name is being typed again (from the button here, or from the shelf's menu). */
  renaming: boolean;
  onRenaming: (renaming: boolean) => void;
  onMenu?: ShelfMenuOpener;
  /** The books, drawn by the window like every list of books. */
  children: ReactNode;
}

/** The page of one shelf: its books, and what can be done with the shelf itself. */
export function ShelfPage({ shelf, shelves, readers, count, controls, onBack, onOpenSearch, onRemoved, renaming, onRenaming: setRenaming, onMenu, children }: PageProps) {
  const { t, i18n } = useTranslation();
  const remove = async () => {
    if (!(await confirmFirst(t("shelves.removeConfirm", { name: shelf.name })))) return;
    const gone = await shelves.remove(shelf.id);
    if (!gone) return;
    onRemoved(shelf.name);
    sayWhereItWent(gone, { shelf: shelf.name });
  };
  return (
    <>
      <nav className="crumbs" aria-label={t("series.breadcrumb")}>
        <button type="button" className="link" onClick={onBack}>
          {t("shelves.title")}
        </button>{" "}
        {i18n.dir() === "rtl" ? "‹" : "›"} <bdi>{shelf.name}</bdi>
      </nav>
      <header className="page-head">
        <div>
          {renaming ? (
            <NameForm
              initial={shelf.name}
              action={t("book.save")}
              onCancel={() => setRenaming(false)}
              onName={async (name) => {
                if (name === shelf.name || (await shelves.change(shelf.id, { name }))) setRenaming(false);
              }}
            />
          ) : (
            <h1 dir="auto" onContextMenu={menuOn(shelf, onMenu)}>
              {shelf.name}
            </h1>
          )}
          <p className="muted">
            {shelf.search ? `${t("shelves.smart")} · ` : ""}
            {t("count.books", { count })}
          </p>
          {shelf.search ? (
            <div className="shelf-search">
              {shelf.search.query.trim() ? (
                <code dir="auto" className="shelf-query">
                  {shelf.search.query}
                </code>
              ) : null}
              <ActiveFilters filters={shelf.search.filters} readers={readers} />
            </div>
          ) : null}
        </div>
        <div className="head-actions">
          {controls}
          <button type="button" className="chip" aria-pressed={shelf.pinned} onClick={() => shelves.change(shelf.id, { pinned: !shelf.pinned })}>
            {t("shelves.pinned")}
          </button>
          {shelf.search ? (
            <button type="button" className="secondary" onClick={onOpenSearch}>
              {t("shelves.openSearch")}
            </button>
          ) : null}
          <button type="button" className="secondary" onClick={() => setRenaming(true)} disabled={renaming}>
            {t("shelves.rename")}
          </button>
          <button type="button" className="link small" onClick={remove}>
            {t("shelves.remove")}
          </button>
        </div>
      </header>
      {count ? children : <p className="muted">{shelf.search ? t("library.noMatch") : t("shelves.emptyShelf")}</p>}
    </>
  );
}

interface MenuProps {
  shelves: Shelves;
  /** What is asked now (words, filters); null when nothing is. */
  search: ShelfSearch | null;
  /** The books shown; null while the search's answer is awaited (the books shown are an older answer's). */
  books: number[] | null;
  /** The smart shelf whose search was opened here, to change it. */
  from: Shelf | null;
}

/**
 * The "Shelves" button of the library: keeps what is asked as a smart shelf, or puts the books
 * shown on a shelf made by hand.
 */
export function ShelfMenu({ shelves, search, books, from }: MenuProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [naming, setNaming] = useState<"smart" | "manual" | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const close = () => {
    setOpen(false);
    setNaming(null);
  };
  useDismiss(open, close, box);
  const manual = shelves.list.filter((s) => !s.search);
  const changed = shelfToUpdate(from, search);
  return (
    <div className="chips shelf-menu-box" ref={box}>
      <button type="button" className="chip" aria-haspopup="dialog" aria-expanded={open} onClick={() => (open ? close() : setOpen(true))}>
        {t("shelves.title")}
        <span aria-hidden="true">▾</span>
      </button>
      {open ? (
        <div className="shelf-menu" {...OVER} role="dialog" aria-label={t("shelves.title")}>
          {changed ? (
            <button
              type="button"
              className="shelf-menu-item"
              onClick={async () => {
                const shelf = await shelves.change(changed.id, { search: search! });
                if (shelf) say(t("shelves.updated", { name: shelf.name }));
                close();
              }}
            >
              {t("shelves.updateSearch", { name: changed.name })}
            </button>
          ) : null}
          {search ? (
            naming === "smart" ? (
              <NameForm
                action={t("shelves.create")}
                onCancel={() => setNaming(null)}
                onName={async (name) => {
                  const shelf = await shelves.create(name, search, []);
                  if (shelf) say(t("shelves.kept", { name: shelf.name }));
                  close();
                }}
              />
            ) : (
              <button type="button" className="shelf-menu-item" onClick={() => setNaming("smart")}>
                <span>
                  <SmartMark /> {t("shelves.keepSearch")}
                </span>
              </button>
            )
          ) : (
            <p className="muted small">{t("shelves.keepHint")}</p>
          )}
          {search && (books === null || books.length) ? (
            <>
              <h3>{t("shelves.putShown")}</h3>
              {manual.map((shelf) => (
                <button
                  key={shelf.id}
                  type="button"
                  className="shelf-menu-item"
                  disabled={!books}
                  onClick={async () => {
                    if (!books) return;
                    const put = await shelves.put(shelf.id, books, true);
                    if (put) sayPut(put, books, true);
                    close();
                  }}
                >
                  <bdi>{shelf.name}</bdi>
                  <span className="muted">{t("count.books", { count: shelf.books.length })}</span>
                </button>
              ))}
              {naming === "manual" ? (
                <NameForm
                  action={t("shelves.create")}
                  onCancel={() => setNaming(null)}
                  onName={async (name) => {
                    if (!books) return;
                    const shelf = await shelves.create(name, null, books);
                    if (shelf) sayPut(shelf, books, true);
                    close();
                  }}
                />
              ) : (
                <button type="button" className="shelf-menu-item" disabled={!books} onClick={() => setNaming("manual")}>
                  {t("shelves.new")}
                </button>
              )}
            </>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

/**
 * The shelves made by hand, ticked when the books are on them: on a book's page for its book, and
 * in the bar at the foot of the page for the books chosen (half ticked when only some are on it).
 * Ticking puts every book on the shelf; unticking takes them all off it.
 */
export function BookShelves({ shelves, books, disabled, up }: { shelves: Shelves; books: number[]; disabled?: boolean; up?: boolean }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [naming, setNaming] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const close = () => {
    setOpen(false);
    setNaming(false);
  };
  useDismiss(open, close, box);
  const manual = shelves.list.filter((s) => !s.search);
  const held = (shelf: Shelf) => books.filter((id) => shelf.books.includes(id)).length;
  const on = manual.filter((s) => held(s) === books.length).length;
  const put = async (shelf: Shelf, checked: boolean) => {
    const done = await shelves.put(shelf.id, books, checked);
    if (done) sayPut(done, books, checked);
  };
  return (
    <div className={up ? "shelf-menu-box book-shelves shelf-menu-up" : "shelf-menu-box book-shelves"} ref={box}>
      <button type="button" className="secondary" aria-haspopup="dialog" aria-expanded={open} onClick={() => (open ? close() : setOpen(true))} disabled={disabled}>
        {t("shelves.title")}
        {on ? <span className="filter-count">{on}</span> : null} <span aria-hidden="true">▾</span>
      </button>
      {open ? (
        <div className="shelf-menu" {...OVER} role="dialog" aria-label={t("shelves.title")}>
          {manual.map((shelf) => {
            const n = held(shelf);
            return (
              <label key={shelf.id} className="filter-row">
                <input
                  type="checkbox"
                  checked={n === books.length}
                  ref={(input) => {
                    if (input) input.indeterminate = n > 0 && n < books.length;
                  }}
                  onChange={(e) => put(shelf, e.currentTarget.checked)}
                />
                <bdi>{shelf.name}</bdi>
              </label>
            );
          })}
          {naming ? (
            <NameForm
              action={t("shelves.create")}
              onCancel={() => setNaming(false)}
              onName={async (name) => {
                const shelf = await shelves.create(name, null, books);
                if (shelf) sayPut(shelf, books, true);
                setNaming(false);
              }}
            />
          ) : (
            <button type="button" className="shelf-menu-item" onClick={() => setNaming(true)}>
              {t("shelves.new")}
            </button>
          )}
        </div>
      ) : null}
    </div>
  );
}
