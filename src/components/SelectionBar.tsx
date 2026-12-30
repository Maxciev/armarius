import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { Point } from "../bookList";
import { useLeaving } from "../leaving";
import { usePlugged } from "../plugged";
import type { KnownReader } from "../readers";
import { sendItems, sendLabel, sendTargets, type SendTarget } from "../sending";
import { ContextMenu, type Menu } from "./ContextMenu";

interface Props {
  count: number;
  /** A change being made to the books chosen: how far it is. */
  busy: { done: number; total: number } | null;
  onRead: (read: boolean) => void;
  /** Opens the dialog that edits the books chosen (see `editBooks.ts`). */
  onEdit: () => void;
  onRemove: () => void;
  /** Asks the sources about the books chosen, straight into their batch (none when the library is only read). */
  onOrganize?: () => void;
  /** The e-readers the library knows: those that have an address are sent to by mail. */
  readers: readonly KnownReader[];
  /** Sends the books chosen to a reader plugged in, or by mail. */
  onSend: (to: SendTarget) => void;
  /** Stops the change being made, after the book being done. */
  onStop: () => void;
  /** The shelves the books are put on or taken off (a library of one's own only). */
  shelves?: ReactNode;
  /** Every action, as the right click lists them: "Mark as unread", "Convert to…" are there only. */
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
 * at 1,280 wide in each of the 17 languages, working or not: what is used less ("Mark as unread",
 * "Convert to…", the right click's other actions) is in "⋯"; "Send to …" is there while a reader
 * is plugged in or has an address. "Organize…" is a button of its own (the maintainer's point 5 on 0.8.0). Where the
 * line is still too long (Russian and Ukrainian with a reader plugged in, a narrow window), "Mark
 * as read" goes into "⋯" as well, which lists it; and where that is not enough (a reader written to
 * by mail, in a narrow window), the reader's name leaves its button, which says "Send to …" and
 * lists it, as it does when there are several. Last, its buttons stand closer (Russian at 900 wide).
 */
export function SelectionBar({ count, busy, onRead, onEdit, onOrganize, onRemove, readers, onSend, onStop, shelves, onMore, onClear }: Props) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  // (looked for while the bar is shown: plugging a reader in is enough)
  const targets = sendTargets(usePlugged(true), readers);
  const [menu, setMenu] = useState<Menu | null>(null);
  // the bar took two lines: once, "Mark as read" is left to "⋯"; twice, the one reader's name to the
  // menu of "Send to …"; three times, the buttons stand closer (for as long as the bar is shown)
  const bar = useRef<HTMLDivElement>(null);
  useLeaving(bar, true);
  const [crowded, setCrowded] = useState(0);
  const only = targets.length === 1 && crowded < 2 ? targets[0] : null;
  useLayoutEffect(() => {
    const first = bar.current?.querySelector<HTMLElement>(".selection-count");
    const last = bar.current?.querySelector<HTMLElement>(":scope > .toast-close");
    // (in a hand the cross is beside the count, before the buttons: the last of these says it)
    const more = [...(bar.current?.querySelectorAll<HTMLElement>(":scope > .secondary") ?? [])].pop();
    if (crowded < 3 && first && last && Math.max(last.offsetTop, more?.offsetTop ?? 0) >= first.offsetTop + Math.max(first.offsetHeight, last.offsetHeight)) setCrowded(crowded + 1);
    // (measured again when what the line holds changes: the count, the work under way, a reader plugged in)
  }, [crowded, count, busy, targets.length, i18n.language]);
  return (
    <div className="selection-bar" data-tight={crowded > 2 || undefined} role="toolbar" aria-label={t("selection.label")} ref={bar}>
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
      {crowded ? null : (
        <button type="button" className="secondary" onClick={() => onRead(true)} disabled={!!busy}>
          {t("book.markRead")}
        </button>
      )}
      {busy ? null : shelves}
      {busy || !onOrganize ? null : (
        <button type="button" className="secondary" onClick={onOrganize}>
          {t("selection.organize")}
        </button>
      )}
      {targets.length ? (
        <button
          type="button"
          className="secondary"
          disabled={!!busy}
          aria-haspopup={only ? undefined : "menu"}
          onClick={(e) => {
            if (only) onSend(only);
            else setMenu({ at: above(e), title: t("menu.sendTo", { name: "…" }), items: sendItems(targets, onSend) });
          }}
        >
          {only ? sendLabel(only) : t("menu.sendTo", { name: "…" })}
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
