import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { Point } from "../bookList";

interface Props {
  count: number;
  /** A change being made to the books chosen: how far it is. */
  busy: { done: number; total: number } | null;
  onRead: (read: boolean) => void;
  /** Opens the dialog that edits the books chosen (see `editBooks.ts`). */
  onEdit: () => void;
  onOrganize: () => void;
  onRemove: () => void;
  /** Stops the change being made, after the book being done. */
  onStop: () => void;
  /** The shelves the books are put on or taken off (a library of one's own only). */
  shelves?: ReactNode;
  /** Every action, as the right click lists them. */
  onMore: (at: Point) => void;
  onClear: () => void;
}

/** What can be done with the books chosen: shown at the foot of the page while some are. */
export function SelectionBar({ count, busy, onRead, onEdit, onOrganize, onRemove, onStop, shelves, onMore, onClear }: Props) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  return (
    <div className="selection-bar" role="toolbar" aria-label={t("selection.label")}>
      <strong className="selection-count" role="status">
        {busy ? t("selection.working", { done: nf.format(busy.done), total: nf.format(busy.total) }) : t("selection.count", { count, n: nf.format(count) })}
      </strong>
      {busy ? (
        <>
          <progress max={busy.total} value={busy.done} />
          <button type="button" className="secondary" onClick={onStop}>
            {t("selection.stop")}
          </button>
        </>
      ) : null}
      {busy ? null : (
        <button type="button" className="secondary" onClick={onEdit} title={`${t("editMany.open")} (E)`}>
          {t("editMany.open")}
        </button>
      )}
      <button type="button" className="secondary" onClick={() => onRead(true)} disabled={!!busy}>
        {t("book.markRead")}
      </button>
      <button type="button" className="secondary" onClick={() => onRead(false)} disabled={!!busy}>
        {t("book.markUnread")}
      </button>
      <button type="button" className="secondary" onClick={onOrganize} disabled={!!busy}>
        {t("selection.organize")}
      </button>
      {busy ? null : shelves}
      <button type="button" className="secondary danger" onClick={onRemove} disabled={!!busy}>
        {t("selection.remove")}
      </button>
      <button
        type="button"
        className="secondary"
        aria-haspopup="menu"
        aria-label={t("selection.more")}
        title={t("selection.more")}
        disabled={!!busy}
        onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          onMore({ x: box.left, y: box.top });
        }}
      >
        <span aria-hidden="true">⋯</span>
      </button>
      <button type="button" className="toast-close" onClick={onClear} aria-label={t("selection.clear")} title={`${t("selection.clear")} (Esc)`}>
        <span aria-hidden="true">×</span>
      </button>
    </div>
  );
}
