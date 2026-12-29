// The shelf "To read": the books one means to read, in an order made by hand. A book moves by its
// two arrows; the first one is what is read next.

import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import type { Point } from "../bookList";
import { sayPut, type Shelf, type Shelves } from "../finding";
import { thumbUrl } from "../library";
import { useLinesOf, type Lines } from "../lines";
import { readableFormat } from "../reading";
import { menuPoint } from "../bookList";

interface Props {
  shelf: Shelf;
  shelves: Shelves;
  lib: LibraryView;
  lines: Lines;
  onOpen: (book: Book) => void;
  onRead: (book: Book) => void;
  onMenu?: (book: Book, at: Point) => void;
}

export function ToReadList({ shelf, shelves, lib, lines, onOpen, onRead, onMenu }: Props) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language);
  const ids = shelf.books;
  const books = useLinesOf(lines, ids);
  useEffect(() => {
    if (ids.length) lines.need(ids, "toRead");
  });
  const list = useRef<HTMLOListElement>(null);
  /** The arrow pressed, to have the focus again once its book moved (React moves the row under it). */
  const pressed = useRef<{ id: number; by: 1 | -1 } | null>(null);
  useEffect(() => {
    const at = pressed.current;
    pressed.current = null;
    if (!at) return;
    const row = list.current?.querySelector(`[data-row="${at.id}"]`);
    // (at an end of the list, its arrow is out of use: the other one takes the focus)
    (row?.querySelector<HTMLButtonElement>(`[data-by="${at.by}"]:not(:disabled)`) ?? row?.querySelector<HTMLButtonElement>("[data-by]:not(:disabled)"))?.focus();
  }, [ids]);

  const move = async (id: number, by: 1 | -1) => {
    const at = ids.indexOf(id);
    if (at + by < 0 || at + by >= ids.length) return;
    const next = [...ids];
    [next[at], next[at + by]] = [next[at + by], next[at]];
    pressed.current = { id, by };
    await shelves.order(shelf.id, next);
  };
  const off = async (id: number) => {
    const done = await shelves.put(shelf.id, [id], false);
    if (done) sayPut(done, [id], false);
  };

  return (
    <>
      <p className="muted small">{t("readingLife.toReadHint")}</p>
      <ol className="to-read" ref={list}>
        {ids.map((id, i) => {
          const book = books.get(id);
          if (!book)
            return (
              <li key={id} data-row={id} className="to-read-row" aria-hidden="true">
                <span className="to-read-place">{number.format(i + 1)}</span>
              </li>
            );
          const cover = thumbUrl(lib, book);
          return (
            <li
              key={id}
              data-row={id}
              className="to-read-row"
              onContextMenu={(e) => {
                e.preventDefault();
                onMenu?.(book, menuPoint(e));
              }}
            >
              <span className="to-read-place">{number.format(i + 1)}</span>
              {cover ? <img className="to-read-cover" src={cover} alt="" loading="lazy" /> : <span className="to-read-cover" aria-hidden="true" />}
              <span className="to-read-what">
                <button type="button" className="link" onClick={() => onOpen(book)}>
                  <bdi>{book.title}</bdi>
                </button>
                <span className="muted small ellipsis" dir="auto">
                  {book.authors.join(", ")}
                </span>
              </span>
              <span className="to-read-do">
                <button type="button" className="secondary" data-by="-1" onClick={() => void move(id, -1)} disabled={i === 0} aria-label={t("readingLife.moveUp", { title: book.title })}>
                  <span aria-hidden="true">↑</span>
                </button>
                <button type="button" className="secondary" data-by="1" onClick={() => void move(id, 1)} disabled={i === ids.length - 1} aria-label={t("readingLife.moveDown", { title: book.title })}>
                  <span aria-hidden="true">↓</span>
                </button>
                <button type="button" className="secondary" onClick={() => onRead(book)} disabled={!readableFormat(book)}>
                  {t("reading.read")}
                </button>
                <button type="button" className="link small" onClick={() => void off(id)}>
                  {t("readingLife.readNextOff")}
                </button>
              </span>
            </li>
          );
        })}
      </ol>
    </>
  );
}
