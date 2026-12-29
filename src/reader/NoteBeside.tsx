import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { Passage, Reader } from "./reader";

/** The space between it and what it is about, and between it and the edges of the stage. */
const GAP = 8;
/** Under this height it would show two lines beside what it is about: it takes the whole page. */
const LOW = 150;

interface Props {
  view: Reader["view"];
  /** What shows of what it is about, in pixels from the corner of the stage. */
  box: Passage["box"] | null;
  /** Its name, for a screen reader; and that of its cross. */
  label: string;
  close: string;
  className?: string;
  children: ReactNode;
  /** The buttons at its foot, before the cross. */
  end?: ReactNode;
  /** Closed by the reader. */
  onClose: () => void;
}

/**
 * Words over the page, beside what they are about: a note beside its call, the meanings of a word.
 * It takes the focus; Escape, a click beside or its cross close it.
 */
export function NoteBeside({ view, box: about, label, close, className, children, end, onClose }: Props) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);

  // Escape closes it before anything else, wherever the focus is
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      onClose();
    };
    const heard = [window, ...(view?.renderer.getContents() ?? []).map(({ doc }) => doc)].filter(Boolean) as (Window | Document)[];
    for (const at of heard) at.addEventListener("keydown", key as EventListener, true);
    return () => {
      for (const at of heard) at.removeEventListener("keydown", key as EventListener, true);
    };
  }, [view, onClose]);

  // over what it is about or under it, where there is more room; on the whole page in a low window
  // (at every drawing: what it says may come after it)
  useLayoutEffect(() => {
    const element = box.current;
    const stage = element?.parentElement;
    if (!element || !stage) return;
    const { clientWidth, clientHeight } = stage;
    const call = about ?? { left: 0, right: clientWidth, top: clientHeight, bottom: clientHeight };
    element.style.maxHeight = "";
    const [over, under] = [call.top - 2 * GAP, clientHeight - call.bottom - 2 * GAP];
    // (a height is seldom whole: rounded down, its last line would have to be scrolled to)
    const tall = Math.max(element.offsetHeight, Math.ceil(element.getBoundingClientRect().height));
    const room = Math.max(over, under);
    const high = Math.min(tall, room >= Math.min(tall, LOW) ? room : clientHeight - 2 * GAP);
    const top = high > room ? GAP : tall <= under || under >= over ? call.bottom + GAP : call.top - GAP - high;
    element.style.maxHeight = `${high}px`;
    element.style.top = `${Math.max(GAP, top)}px`;
    element.style.left = `${Math.max(GAP, Math.min((call.left + call.right - element.offsetWidth) / 2, clientWidth - element.offsetWidth - GAP))}px`;
  });
  useEffect(() => box.current?.focus({ preventScroll: true }), []);

  return (
    <>
      {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- a click beside closes it, Escape does from the keyboard */}
      <div className="reading-footnote-beside" onClick={onClose} />
      <div className={`reading-panel reading-footnote${className ? ` ${className}` : ""}`} role="dialog" aria-label={label} tabIndex={-1} ref={box}>
        {children}
        <div className="reading-footnote-end">
          {end}
          <button type="button" className="secondary reading-footnote-close" onClick={onClose} aria-label={t(close)} title={t(close)}>
            <span aria-hidden="true">×</span>
          </button>
        </div>
      </div>
    </>
  );
}
