// A dialog: what every window over the page does with the keyboard, written once.
//
// - The focus goes in (on `first`, else on the dialog itself), stays in (Tab and Shift+Tab go
//   round its controls), and comes back where it was once the dialog is closed.
// - Escape closes it, and only it: the page under it does not see the key.
// - Its title is said: the dialog is named by its title (`labelledBy`) or by `label`.
// - A dialog opened from another one (a cover looked at from a book's form) takes the keys
//   while it is open; the one under it has them back once it closes.

import { useEffect, useRef, type FormEvent, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { useLeaving } from "../leaving";

/** The dialogs open, the last opened last: only it answers the keys. */
const open: object[] = [];

/** What can take the focus by Tab, in the order of the page. */
const STOPS = 'button, input, select, textarea, a[href], summary, [tabindex]:not([tabindex="-1"])';

/** The controls of `root` that Tab goes through: neither disabled, nor hidden. */
export function stopsOf(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(STOPS)].filter(
    (e) =>
      !(e as HTMLButtonElement).disabled &&
      e.getAttribute("tabindex") !== "-1" &&
      !e.closest("[inert], [hidden]") &&
      // (a control drawn nowhere: in a fold closed, or hidden by the styles)
      (typeof e.checkVisibility !== "function" || e.checkVisibility()),
  );
}

/**
 * Lends any element the dialog's keyboard. `first` says where the focus goes on opening: a
 * selector inside `root`, or nothing for `root` itself (which needs `tabIndex={-1}`). With
 * `selectText`, the text of the field given the focus is chosen whole, to be typed over.
 * `onKey` sees each key first and says whether it took it (the arrows of a viewer).
 */
export function useDialog(
  root: RefObject<HTMLElement | null>,
  { onClose, first, selectText, onKey }: { onClose: () => void; first?: string; selectText?: boolean; onKey?: (e: KeyboardEvent) => boolean },
) {
  // (the latest handlers, for the listener set up once)
  const latest = useRef({ onClose, onKey });
  useEffect(() => {
    latest.current = { onClose, onKey };
  });
  // what had the focus before the dialog opened
  const opener = useRef<HTMLElement | null>(null);
  useEffect(() => {
    const me = {};
    open.push(me);
    const at = document.activeElement as HTMLElement | null;
    // (set up again with the focus already inside, as React does in development: the opener stays)
    if (!opener.current || !root.current?.contains(at)) opener.current = at;
    const before = opener.current;
    const element = root.current;
    const target = first ? element?.querySelector<HTMLElement>(first) : element;
    (target ?? element)?.focus({ preventScroll: true });
    if (selectText && target instanceof HTMLInputElement) target.select();
    const key = (e: KeyboardEvent) => {
      if (open[open.length - 1] !== me || !root.current) return;
      if (latest.current.onKey?.(e)) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        latest.current.onClose();
      } else if (e.key === "Tab") {
        const stops = stopsOf(root.current);
        if (!stops.length) {
          e.preventDefault();
          return;
        }
        const [firstStop, lastStop] = [stops[0], stops[stops.length - 1]];
        const at = document.activeElement as HTMLElement | null;
        const inside = !!at && stops.includes(at);
        if (e.shiftKey && (!inside || at === firstStop)) {
          e.preventDefault();
          lastStop.focus();
        } else if (!e.shiftKey && (!inside || at === lastStop)) {
          e.preventDefault();
          firstStop.focus();
        }
      }
    };
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("keydown", key, true);
      open.splice(open.indexOf(me), 1);
      // Back where it was, once the key that closed it is over (an Enter that applied a change
      // would else press what is given the focus back), unless what was done took it elsewhere.
      setTimeout(() => {
        const now = document.activeElement;
        if (before?.isConnected && (!now || now === document.body || !now.isConnected)) before.focus({ preventScroll: true });
      }, 0);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- set up once: what changes later is read from `latest`
  }, []);
}

type Shared = Omit<HTMLAttributes<HTMLElement>, "onSubmit" | "role" | "children">;

interface Props extends Shared {
  /** A form, whose Enter submits; else a plain box. */
  as?: "form" | "div";
  onClose: () => void;
  /** The id of its title, which names it; else `label`. */
  labelledBy?: string;
  label?: string;
  /** Where the focus goes on opening (see `useDialog`). */
  first?: string;
  selectText?: boolean;
  onKey?: (e: KeyboardEvent) => boolean;
  onSubmit?: (e: FormEvent<HTMLFormElement>) => void;
  /** Over a veil that closes it when clicked (the default); `false`: drawn where it is, the page hidden by its own styles. */
  veil?: boolean;
  /** A ref of its own, to the box. */
  boxRef?: RefObject<HTMLElement | null>;
  children: ReactNode;
}

/** A dialog over the page: see the head of this file. */
export function Dialog({ as = "div", onClose, labelledBy, label, first, selectText, onKey, onSubmit, veil = true, boxRef, children, ...rest }: Props) {
  const own = useRef<HTMLElement | null>(null);
  const root = boxRef ?? own;
  useDialog(root, { onClose, first, selectText, onKey });
  // (with its veil, it fades as it goes)
  const over = useRef<HTMLDivElement>(null);
  useLeaving(over);
  const shared = {
    ...rest,
    role: "dialog",
    "aria-modal": true,
    "aria-labelledby": labelledBy,
    "aria-label": labelledBy ? undefined : label,
    // (the focus may be given to the box itself, when nothing inside is to have it first)
    tabIndex: rest.tabIndex ?? (first ? undefined : -1),
  } as const;
  const box =
    as === "form" ? (
      <form {...shared} ref={root as RefObject<HTMLFormElement | null>} onSubmit={onSubmit}>
        {children}
      </form>
    ) : (
      <div {...shared} ref={root as RefObject<HTMLDivElement | null>}>
        {children}
      </div>
    );
  if (!veil) return box;
  return createPortal(
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- a click beside the dialog closes it, Escape does from the keyboard
    <div className="veil" ref={over} onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      {box}
    </div>,
    document.body,
  );
}
