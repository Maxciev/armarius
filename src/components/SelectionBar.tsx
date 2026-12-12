import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { Point } from "../bookList";
import type { ReaderDevice } from "../types";
import { usePlugged } from "../plugged";
import { ContextMenu, type Menu } from "./ContextMenu";

interface Props {
  count: number;
  /** A change being made to the books chosen: how far it is. */
  busy: { done: number; total: number } | null;
  onRead: (read: boolean) => void;
  /** Opens the dialog that edits the books chosen (see `editBooks.ts`). */
  onEdit: () => void;
  onRemove: () => void;
  /** Sends the books chosen to a reader plugged in. */
  onSend: (reader: ReaderDevice) => void;
  /** Stops the change being made, after the book being done. */
  onStop: () => void;
  /** The shelves the books are put on or taken off (a library of one's own only). */
  shelves?: ReactNode;
  /** Every action, as the right click lists them: "Mark as not read", "Organize…", "Convert to…" are there only. */
  onMore: (at: Point) => void;
  onClear: () => void;
}

/** Where a menu opened by one of the bar's buttons opens: above it. */
function above(e: { currentTarget: HTMLElement }): Point {
  const box = e.currentTarget.getBoundingClientRect();
  return { x: box.left, y: box.top };
}

/**
 * What can be done with the books chosen: shown at the foot of the page while some are. One line
 * at 1,280 wide in each of the 17 languages, working or not: what is used less ("Mark as not read",
 * "Organize…", "Convert to…", the right click's other actions) is in "⋯"; "Send to …" is there
 * while a reader is plugged in.
 */
export function SelectionBar({ count, busy, onRead, onEdit, onRemove, onSend, onStop, shelves, onMore, onClear }: Props) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  // (looked for while the bar is shown: plugging a reader in is enough)
  const readers = usePlugged(true);
  const [menu, setMenu] = useState<Menu | null>(null);
  const reader = readers.length === 1 ? readers[0] : null;
  const readerName = (r: ReaderDevice) => r.name || t("reader.title");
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
      {busy ? null : shelves}
      {readers.length ? (
        <button
          type="button"
          className="secondary"
          disabled={!!busy}
          aria-haspopup={reader ? undefined : "menu"}
          onClick={(e) => {
            if (reader) onSend(reader);
            else setMenu({ at: above(e), title: t("menu.sendTo", { name: "…" }), items: readers.map((r) => ({ key: r.root, label: readerName(r), onSelect: () => onSend(r) })) });
          }}
        >
          {t("menu.sendTo", { name: reader ? readerName(reader) : "…" })}
        </button>
      ) : null}
      <button type="button" className="secondary danger" onClick={onRemove} disabled={!!busy}>
        {t("selection.remove")}
      </button>
      <button type="button" className="secondary" aria-haspopup="menu" aria-label={t("selection.more")} title={t("selection.more")} disabled={!!busy} onClick={(e) => onMore(above(e))}>
        <span aria-hidden="true">⋯</span>
      </button>
      <button type="button" className="toast-close" onClick={onClear} aria-label={t("selection.clear")} title={`${t("selection.clear")} (Esc)`}>
        <span aria-hidden="true">×</span>
      </button>
      {menu ? <ContextMenu menu={menu} onClose={() => setMenu(null)} /> : null}
    </div>
  );
}
