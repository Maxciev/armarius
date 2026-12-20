// The Tags page (session 36 of the audit): each tag with how many books have it and three of their
// covers, drawn as the Series and Authors pages are (`GroupGrid`), asked of the index 120 rows at a
// time (`library_tags`). A tag opened is the Library's wall with that tag as its filter: not a page
// of its own. A tag renamed, or made one with another by giving it that one's name, is the write
// of the books chosen on every book that has it, one gesture (`bookActions.renameTag`); offered
// from the card's menu and by F2, said before it is written. A file of its own, loaded when the
// page is first asked for.

import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { LibraryView } from "../types";
import type { Point } from "../bookList";
import type { View } from "../view";
import type { BookActions } from "../bookActions";
import type { LineSource } from "../lines";
import type { LibraryEvents } from "../libraryEvents";
import { tidyName, type TagLine, type TagRenaming } from "../questions";
import type { Menu } from "./ContextMenu";
import { GroupGrid } from "./GroupGrid";
import { CardStack, useCardCovers } from "./SeriesList";
import { remember, remembered } from "../keys";
import { useGroupPages } from "../groupPages";
import { tagMenu } from "../menus";
import { useTagOpening, type TagOpening } from "../useTagsPage";

interface Props {
  lib: LibraryView;
  /** The lines of the books, for the covers of each card. */
  lines: LineSource;
  events: LibraryEvents;
  query: string;
  /** The Library page's filters: a tag opened is the wall filtered on it. */
  library: TagOpening;
  actions: BookActions;
  setView: (view: View) => void;
  setMenu: (menu: Menu | null) => void;
  /** Whether the books can be written (not while the library is read). */
  editable: boolean;
  scrollRef: RefObject<HTMLElement | null>;
  /** What the page says while it has nothing and nothing is typed (`Beginning`). */
  empty?: ReactNode;
}

type Order = "size" | "name";
const ORDERS: Order[] = ["size", "name"];
// the order chosen, kept on this device
const KEPT = "armarius.tags.order";

/** The library by tag: each with how many books have it, and three of their covers. */
export function TagsPage({ lib, lines, events, query, library, actions, setView, setMenu, editable, scrollRef, empty }: Props) {
  const { t, i18n } = useTranslation();
  const [order, setOrder] = useState<Order>(() => remembered(KEPT, ORDERS, "size"));
  useEffect(() => remember(KEPT, order), [order]);
  // the tags for what is typed (their names; a field, as `author:tolkien`, of their books), a page at a time
  const pages = useGroupPages("tags", query, order, i18n.language, events);
  const onDrawn = useCardCovers(pages, lines, (tag: TagLine) => tag.firsts, "tags");
  const total = pages.total ?? 0;
  const open = useTagOpening(library, setView);
  // the tag being renamed: its name and its count
  const [renaming, setRenaming] = useState<{ name: string; books: number } | null>(null);
  const rename = (name: string) => {
    if (!editable) return;
    const books = rowNamed(name)?.books ?? 0;
    setRenaming({ name, books });
  };
  const rowNamed = (name: string) => {
    for (let index = 0; index < total; index++) if (pages.get(index)?.name === name) return pages.get(index);
    return undefined;
  };

  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("nav.tags")}</h1>
          <p className="muted">{pages.total === null ? " " : query ? t("tags.results", { count: total, query }) : t("count.tags", { count: total })}</p>
        </div>
        <div className="chips" role="group" aria-label={t("tags.sortAria")}>
          <button type="button" className="chip" aria-pressed={order === "size"} onClick={() => setOrder("size")}>
            {t("series.largest")}
          </button>
          <button type="button" className="chip" aria-pressed={order === "name"} onClick={() => setOrder("name")}>
            {t("series.name")}
          </button>
        </div>
      </header>
      {pages.total === 0 ? query.trim() ? <p className="muted">{t("library.noMatch")}</p> : empty : null}
      <GroupGrid
        count={total}
        item={(index) => pages.get(index)}
        list={pages}
        onDrawn={onDrawn}
        name={(tag) => tag.name}
        onOpen={open}
        onMenu={(name, at: Point) => setMenu({ at, title: name, items: tagMenu(t, editable, { open: () => open(name), rename: () => rename(name) }) })}
        onRename={rename}
        scrollRef={scrollRef}
        card={(tag) => (
          <>
            <CardStack lib={lib} lines={lines} ids={tag.firsts} />
            <span className="series-name" dir="auto">
              {tag.name}
            </span>
            <span className="pill">{t("count.books", { count: tag.books })}</span>
          </>
        )}
      />
      {renaming ? (
        <RenameTag
          key={renaming.name}
          name={renaming.name}
          books={renaming.books}
          onClose={() => setRenaming(null)}
          onRename={(to) => {
            setRenaming(null);
            void actions.renameTag(renaming.name, to);
          }}
        />
      ) : null}
    </>
  );
}

/**
 * The tag's new name, and what it will do before it is done: how many books change, and, for the
 * name of another tag, that the two become one.
 */
function RenameTag({ name, books, onClose, onRename }: { name: string; books: number; onClose: () => void; onRename: (to: string) => void }) {
  const { t } = useTranslation();
  const root = useRef<HTMLFormElement>(null);
  const [to, setTo] = useState(name);
  const wanted = tidyName(to);
  const same = !wanted || wanted === tidyName(name);
  // what the index says the renaming would do, for the name typed (asked as it is typed)
  const [said, setSaid] = useState<{ to: string; renaming: TagRenaming } | null>(null);
  useEffect(() => {
    if (same) return;
    let gone = false;
    const timer = window.setTimeout(() => {
      invoke<TagRenaming>("tag_renaming", { from: name, to: wanted }).then(
        (renaming) => !gone && setSaid({ to: wanted, renaming }),
        () => !gone && setSaid(null),
      );
    }, 120);
    return () => {
      gone = true;
      window.clearTimeout(timer);
    };
  }, [name, wanted, same]);
  const renaming = said && said.to === wanted && !same ? said.renaming : null;
  const changing = t("count.books", { count: renaming?.books ?? books });

  // the keyboard: Escape closes, Tab stays in the dialog, the name chosen whole to be typed over
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    root.current?.querySelector<HTMLInputElement>("input")?.select();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      } else if (e.key === "Tab" && root.current) {
        const stops = [...root.current.querySelectorAll<HTMLElement>("button:not([disabled]), input")];
        const [first, last] = [stops[0], stops[stops.length - 1]];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last?.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first?.focus();
        }
      }
    };
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("keydown", key, true);
      setTimeout(() => before?.focus?.(), 0);
    };
  }, [onClose]);

  return createPortal(
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- a click beside the dialog closes it, Escape does from the keyboard
    <div className="veil" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <form
        className="panel rename-tag"
        role="dialog"
        aria-modal="true"
        aria-labelledby="rename-tag-title"
        ref={root}
        onSubmit={(e) => {
          e.preventDefault();
          if (renaming?.books) onRename(wanted);
        }}
      >
        <h2 id="rename-tag-title">{t("tags.renameTitle", { name })}</h2>
        <label className="book-field">
          <span>{t("tags.newName")}</span>
          <input dir="auto" value={to} spellCheck={false} onChange={(e) => setTo(e.currentTarget.value)} />
        </label>
        <p className="edit-books-said" role="status">
          {same || !renaming ? " " : renaming.joins ? t("tags.joins", { name: wanted, has: t("count.books", { count: renaming.joins }), books: changing }) : t("tags.willChange", { books: changing })}
        </p>
        <div className="book-form-actions">
          <button type="button" className="secondary" onClick={onClose}>
            {t("book.cancel")}
          </button>
          <button type="submit" className="primary" disabled={!renaming?.books}>
            {renaming?.joins ? t("tags.join") : t("tags.rename")}
          </button>
        </div>
      </form>
    </div>,
    document.body,
  );
}
