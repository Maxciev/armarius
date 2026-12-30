// A box where a name is typed (an author, a series, a tag…), which completes itself with the names
// the library knows (`completing.ts`): the rest of the first one is written ahead, chosen, as a
// browser's address bar does, and the others are listed under the box.
//
// What is written ahead is not typed yet: the box's value stays what the hand typed until the name
// is taken, by Enter, Tab, End or the arrow that goes on, or by a click in the list. Escape, a key
// that goes back, a click elsewhere leave what was typed and nothing more. A key that types goes
// over it, so a new name is typed as if nothing had been offered.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { namesOf, offered, restOf, typedAt, type Name, type NameKind } from "../completing";
import type { Count } from "../finding";
import { useLatest } from "../latest";
import { OVER } from "../popover";

type Field = HTMLInputElement | HTMLTextAreaElement;

/** What the box is given: its value (with what is written ahead) and what tells a screen reader of the list. */
interface BoxProps {
  value: string;
  autoComplete: "off";
  "aria-autocomplete": "both";
  "aria-controls"?: string;
  "aria-activedescendant"?: string;
}

interface Props {
  kind: NameKind;
  /** What the box is called: its list is named by it. */
  label: string;
  /** What stands between two names, in a box that holds several. */
  separator?: RegExp;
  value: string;
  onText: (text: string) => void;
  /** Given the name taken by Enter or a click, in place of writing it in the box (a tag becomes a chip). */
  onTaken?: (name: string) => void;
  /** The box itself, an `input` or a `textarea`; what is typed in it goes to `onText`. */
  children: (box: BoxProps, onText: (text: string) => void) => ReactNode;
}

const NO_NAMES: Name[] = [];

export function NameBox({ kind, label, separator, value, onText, onTaken, children }: Props) {
  const { i18n } = useTranslation();
  const id = useId();
  const box = useRef<HTMLSpanElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const fieldOf = () => box.current?.querySelector<Field>("input, textarea") ?? null;
  const [counts, setCounts] = useState<Count[]>([]);
  const names = useMemo(() => namesOf(counts), [counts]);
  // the text the hand just typed, and where the caret was: names are offered for it and nothing else
  const [hand, setHand] = useState<{ text: string; caret: number } | null>(null);
  // the line of the list the arrows chose; null: the one written ahead, if there is one
  const [chosen, setChosen] = useState<number | null>(null);

  const at = hand && hand.text === value ? typedAt(value, hand.caret, separator) : null;
  const typed = at?.typed ?? "";
  const others = at?.others.join("\n") ?? "";
  const offer = useMemo(() => (typed ? offered(names, typed, others.split("\n")) : { names: NO_NAMES, ahead: false }), [names, typed, others]);
  const open = offer.names.length > 0;
  const active = chosen ?? (offer.ahead ? 0 : -1);
  const name = offer.names[active]?.value;
  const ahead = (at && name && restOf(name, typed)) || "";
  const caret = hand?.caret ?? 0;
  const shown = ahead ? value.slice(0, caret) + ahead + value.slice(caret) : value;

  const close = () => {
    setHand(null);
    setChosen(null);
  };
  // the caret as it has to be once the text is drawn: before what is written ahead, which is chosen
  const wanted = useRef<number | null>(null);
  useLayoutEffect(() => {
    const field = fieldOf();
    if (!field || document.activeElement !== field) return;
    if (ahead) field.setSelectionRange(caret, caret + ahead.length);
    else if (wanted.current !== null) field.setSelectionRange(wanted.current, wanted.current);
    wanted.current = null;
  }, [ahead, caret, shown]);

  const take = (taken: string, whole: boolean) => {
    if (!at) return;
    close();
    if (whole && onTaken) {
      onTaken(taken);
      return;
    }
    wanted.current = at.from + taken.length;
    onText(value.slice(0, at.from) + taken + value.slice(caret));
  };

  // Before the dialog's own keys (`Dialog.tsx`, on the document) and the page's: while names are
  // offered, Escape closes their list and nothing else, and Enter sends no form.
  const key = useLatest((e: KeyboardEvent) => {
    if (e.target !== fieldOf() || e.isComposing) return;
    const own = () => {
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    const plain = !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey;
    if (step && plain) {
      own();
      const count = offer.names.length;
      setChosen(active < 0 ? (step > 0 ? 0 : count - 1) : (active + step + count) % count);
    } else if (e.key === "Escape") {
      own();
      wanted.current = caret;
      close();
    } else if (name && plain && e.key === "Enter") {
      own();
      take(name, true);
    } else if (name && plain && e.key === "Tab") {
      // (and the keyboard goes on to the next box)
      flushSync(() => take(name, false));
    } else if (ahead && plain && (e.key === "End" || e.key === (getComputedStyle(e.target as Field).direction === "rtl" ? "ArrowLeft" : "ArrowRight"))) {
      own();
      take(name!, false);
    } else if (/^(Arrow|Home$|End$|Page|Enter$|Tab$)/.test(e.key) || ((e.ctrlKey || e.metaKey) && !["Control", "Meta", "Shift", "Alt", "AltGraph"].includes(e.key) && !e.altKey)) {
      // what was not typed goes before the key does its work
      wanted.current = caret;
      flushSync(close);
    }
  });
  const place = useLatest(() => {
    const [field, panel] = [fieldOf(), list.current];
    if (!field || !panel) return;
    const rect = field.getBoundingClientRect();
    const margin = 8;
    const under = window.innerHeight - rect.bottom - margin;
    const above = rect.top - margin;
    const height = panel.scrollHeight + 2;
    const up = height > under && above > under;
    panel.style.maxHeight = `${Math.max(80, up ? above : under)}px`;
    // (wider than a narrow box, where the window has the room: the names are read whole)
    const width = Math.min(Math.max(rect.width, 288), window.innerWidth - 2 * margin);
    const start = getComputedStyle(field.parentElement!).direction === "rtl" ? rect.right - width : rect.left;
    panel.style.width = `${width}px`;
    panel.style.left = `${Math.max(margin, Math.min(start, window.innerWidth - width - margin))}px`;
    panel.style.top = up ? "auto" : `${rect.bottom + 2}px`;
    panel.style.bottom = up ? `${window.innerHeight - rect.top + 2}px` : "auto";
  });
  useLayoutEffect(() => {
    if (open) place.current();
  }, [open, offer, place]);
  useEffect(() => {
    if (!open) return;
    const pressed = (e: KeyboardEvent) => key.current(e);
    const moved = () => place.current();
    window.addEventListener("keydown", pressed, true);
    window.addEventListener("scroll", moved, true);
    window.addEventListener("resize", moved);
    return () => {
      window.removeEventListener("keydown", pressed, true);
      window.removeEventListener("scroll", moved, true);
      window.removeEventListener("resize", moved);
    };
  }, [open, key, place]);

  const nf = new Intl.NumberFormat(i18n.language);
  return (
    <span
      ref={box}
      className="name-box"
      onFocus={() => {
        // (read each time: a name saved a moment ago is offered. Without them the box is a plain one)
        invoke<Count[]>("library_names", { kind })
          .then(setCounts)
          .catch(() => setCounts([]));
      }}
      onBlur={close}
      onPointerDown={() => {
        if (hand) close();
      }}
      onInput={(e) => {
        // (heard as the event comes back up, with the box's own handler: on its way down, a browser
        // lets React draw the old text over the new one between the two, and the letter is lost)
        // Letters taken away: nothing is written back over them; composed: offered once they are.
        const event = e.nativeEvent as InputEvent;
        const field = e.target as Field;
        // (the last letter typed over the same one written ahead: the text did not change, so React
        // tells the box nothing, and the letter would be lost)
        if (ahead && field.value === shown) onText(field.value);
        setChosen(null);
        setHand(event.isComposing || event.inputType?.startsWith("delete") ? null : { text: field.value, caret: field.selectionStart ?? field.value.length });
      }}
      onCompositionEnd={() => {
        const field = fieldOf();
        if (field) setHand({ text: field.value, caret: field.selectionStart ?? field.value.length });
      }}
    >
      {children(
        {
          value: shown,
          autoComplete: "off",
          "aria-autocomplete": "both",
          "aria-controls": open ? id : undefined,
          "aria-activedescendant": open && active >= 0 ? `${id}-${active}` : undefined,
        },
        onText,
      )}
      {open
        ? createPortal(
            <div ref={list} id={id} className="context-menu name-list" {...OVER} role="listbox" aria-label={label}>
              {offer.names.map((one, i) => (
                // eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/interactive-supports-focus -- the keyboard stays in the box, which names the line it is on (aria-activedescendant)
                <div
                  key={one.value}
                  id={`${id}-${i}`}
                  role="option"
                  aria-selected={i === active}
                  className="palette-item"
                  // (the box keeps the keyboard, and what is typed in it, until the click is done)
                  onPointerDown={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                  }}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => take(one.value, true)}
                >
                  <span className="ellipsis" dir="auto">
                    {one.value}
                  </span>
                  <span className="muted small" aria-hidden="true">
                    {nf.format(one.books)}
                  </span>
                </div>
              ))}
            </div>,
            document.body,
          )
        : null}
    </span>
  );
}
