import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import { onNotes } from "../notes";

interface Props {
  book: number;
  count: number;
  /** Opens the book on its notes; nothing when it has no file the reader shows. */
  onOpen?: () => void;
  /** The book is being edited: opening it waits. */
  disabled?: boolean;
  /** Its notes changed: they are to be counted again. */
  onChanged: () => void;
}

/** On a book's page: how many highlights, notes and bookmarks it has, which opens them in the reader. */
export default function BookNotes({ book, count, onOpen, disabled, onChanged }: Props) {
  const { t, i18n } = useTranslation();
  const changed = useLatest(onChanged);
  // (by a sync tool, by a merge, or in the reader, open over this page)
  useEffect(() => onNotes((ids) => (!ids || ids.includes(book)) && changed.current(), { ours: true }), [book, changed]);
  if (!count) return null;
  const said = t("reader.notes.count", { n: new Intl.NumberFormat(i18n.language).format(count) });
  return onOpen ? (
    <button type="button" className="secondary" onClick={onOpen} disabled={disabled}>
      {said}
    </button>
  ) : (
    <p className="muted small">{said}</p>
  );
}
