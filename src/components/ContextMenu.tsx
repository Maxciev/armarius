import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useLatest } from "../latest";
import type { Point } from "../bookList";
import { OVER } from "../popover";

export interface MenuItem {
  key: string;
  label: string;
  onSelect: () => void;
  disabled?: boolean;
  /** Something that takes away (removing a book): drawn apart. */
  danger?: boolean;
  /** A line is drawn above this entry. */
  separated?: boolean;
  /** The keys that do the same. */
  keys?: string;
  /** An entry that is on or off (a shelf the books are on): ticked when on. */
  checked?: boolean;
  /** A line under the label: why an entry is greyed, say. */
  note?: string;
}

export interface Menu {
  at: Point;
  /** What the menu is about: a title, "12 books". */
  title: string;
  items: MenuItem[];
}

/**
 * The menu of a right click (or of the menu key): opened where the pointer is, kept inside the
 * window, walked with the arrows, closed by Escape, a click elsewhere, or the page scrolling.
 */
export function ContextMenu({ menu, onClose }: { menu: Menu; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<Point | null>(null);

  // inside the window: a menu opened near an edge opens toward the middle
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const margin = 8;
    const put = () => {
      const { width, height } = element.getBoundingClientRect();
      const lowest = window.innerHeight - height - margin;
      setPlace({
        x: Math.max(margin, Math.min(menu.at.x, window.innerWidth - width - margin)),
        // (never lower than the window's foot, were its button half out of a low window)
        y: Math.max(margin, Math.min(lowest, menu.at.y > lowest ? menu.at.y - height : menu.at.y)),
      });
    };
    put();
    // (what it offers may come after it: an e-reader found, once it is open)
    const grown = new ResizeObserver(put);
    grown.observe(element);
    return () => grown.disconnect();
  }, [menu]);

  const close = useLatest(onClose);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    // (the menu itself, for the end: by then the ref may have let it go)
    const own = box.current;
    const stops = () => [...(box.current?.querySelectorAll<HTMLElement>("button:not([disabled])") ?? [])];
    stops()[0]?.focus({ preventScroll: true });
    // (given back only when the menu is closed without an action taking the keyboard elsewhere)
    let giveBack = true;
    const leave = (back = true) => {
      giveBack = back;
      close.current();
    };
    const key = (e: KeyboardEvent) => {
      const all = stops();
      const at = all.indexOf(document.activeElement as HTMLElement);
      if (e.key === "Escape" || e.key === "Tab") {
        e.preventDefault();
        e.stopPropagation();
        leave();
      } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        e.stopPropagation();
        all[(at + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
      } else if (e.key === "Home" || e.key === "End") {
        e.preventDefault();
        e.stopPropagation();
        all[e.key === "Home" ? 0 : all.length - 1]?.focus();
      } else if (e.key !== "Enter" && e.key !== " ") {
        // no other key reaches the page under the menu
        e.stopPropagation();
      }
    };
    const outside = (e: Event) => {
      if (!box.current?.contains(e.target as Node)) leave(e.type !== "pointerdown");
    };
    const away = () => leave();
    window.addEventListener("keydown", key, true);
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("wheel", outside, true);
    window.addEventListener("blur", away);
    window.addEventListener("resize", away);
    return () => {
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("wheel", outside, true);
      window.removeEventListener("blur", away);
      window.removeEventListener("resize", away);
      if (giveBack && before?.isConnected && (document.activeElement === document.body || own?.contains(document.activeElement))) before.focus({ preventScroll: true });
    };
  }, [menu, close]);

  return (
    // eslint-disable-next-line jsx-a11y/interactive-supports-focus -- the focus goes to the menu's items, not to the menu
    <div
      ref={box}
      className="context-menu"
      {...OVER}
      role="menu"
      aria-label={menu.title}
      // (not hidden while it is being placed: what is hidden cannot take the keyboard)
      style={{ left: place?.x ?? menu.at.x, top: place?.y ?? menu.at.y, opacity: place ? 1 : 0 }}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div className="context-menu-title" dir="auto">
        {menu.title}
      </div>
      {menu.items.map((item) => (
        <button
          key={item.key}
          data-key={item.key}
          type="button"
          role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
          aria-checked={item.checked}
          className={[item.danger ? "danger" : "", item.separated ? "separated" : ""].join(" ").trim() || undefined}
          disabled={item.disabled}
          onClick={() => {
            onClose();
            item.onSelect();
          }}
        >
          <span>
            {item.checked === undefined ? null : (
              <span className="menu-check" aria-hidden="true">
                {item.checked ? "✓" : ""}
              </span>
            )}
            {item.note ? (
              <span className="menu-label">
                {item.label}
                <small className="menu-note">{item.note}</small>
              </span>
            ) : (
              item.label
            )}
          </span>
          {item.keys ? (
            <kbd className="menu-keys" dir="ltr">
              {item.keys}
            </kbd>
          ) : null}
        </button>
      ))}
    </div>
  );
}
