import { Fragment, createElement, useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import { FONT_FACES } from "../reading";
import { callOf, noteOf, type Note, type Piece } from "./footnotes";
import type { Passage, Reader } from "./reader";
import { boxOf } from "./usePassage";

/** The space between the note and its call, and between the note and the edges of the stage. */
const GAP = 8;
/** Under this height a note beside its call would show two lines: it takes the whole page. */
const LOW = 150;

interface Shown {
  note: Note;
  /** Its call in the page, and where it leads. */
  a: HTMLElement;
  href: string;
  /** What shows of the call, in pixels from the corner of the stage. */
  box: Passage["box"] | null;
  /** What the reader was when it opened: another page, another panel, another look, and it closes. */
  cfi: string | undefined;
  panel: string | null;
  look: Reader["look"];
}

/** A piece of a note drawn: its tag, and nothing else of the book's. */
function draw(piece: Piece, key: number, go: (href: string) => void): ReactNode {
  if (typeof piece === "string") return piece;
  const { tag, lang, dir, href, src, pieces } = piece;
  if (tag === "img") return <img key={key} src={src} alt={String(pieces[0] ?? "")} />;
  const inside = pieces.map((one, n) => draw(one, n, go));
  if (href)
    return (
      <button key={key} type="button" className="reading-footnote-link" onClick={() => go(href)}>
        {inside}
      </button>
    );
  return createElement(tag, { key, lang, dir }, ...(tag === "br" ? [] : inside));
}

/**
 * The notes of the book, over its page: a call pressed shows its note beside it. It listens to the
 * engine as long as the book is open; a link that is no call goes where it went.
 */
export function Footnote({ reader }: { reader: Reader }) {
  const { t } = useTranslation();
  const { view, panel, look, goTo } = reader;
  const [open, setOpen] = useState<Shown | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const latest = useLatest({ panel, look, goTo });
  const shown = open && open.panel === panel && open.look === look ? open : null;

  // (from the moment the page is drawn: an effect left for later would let the first call pressed be followed)
  useLayoutEffect(() => {
    if (!view) return;
    // (the last link pressed is the one answered, unless the page was turned since)
    let asked = 0;
    let from: string | undefined;
    const pressed = (e: CustomEvent<{ a: HTMLAnchorElement; href: string }>) => {
      const { a, href } = e.detail;
      const mine = (asked += 1);
      from = view.lastLocation?.cfi;
      setOpen(null);
      const call = callOf(a);
      if (!call) return;
      e.preventDefault();
      noteOf(view, a, href, call)
        .catch((fault) => {
          console.error("the note could not be read", fault);
          return null;
        })
        .then((note) => {
          if (mine !== asked) return;
          const { goTo, panel, look } = latest.current;
          if (!note) return void goTo(href);
          const stage = view.closest<HTMLElement>(".reading-stage");
          setOpen({ note, a, href, box: stage && boxOf(a, a.ownerDocument, stage, view), cfi: view.lastLocation?.cfi, panel, look });
        });
    };
    // (the engine says its place again for a link that takes the focus: the page is the same)
    const turned = (e: CustomEvent<{ cfi?: string }>) => {
      if (e.detail.cfi !== from) asked += 1;
      setOpen((now) => (now && now.cfi === e.detail.cfi ? now : null));
    };
    const sized = () => setOpen(null);
    view.addEventListener("link", pressed);
    view.addEventListener("relocate", turned);
    window.addEventListener("resize", sized);
    return () => {
      asked = -1;
      view.removeEventListener("link", pressed);
      view.removeEventListener("relocate", turned);
      window.removeEventListener("resize", sized);
    };
  }, [view, latest]);

  /** Closed by the reader: the focus goes back to the call. */
  const close = useCallback(() => {
    setOpen(null);
    shown?.a.focus?.({ preventScroll: true });
  }, [shown]);

  // Escape closes the note before anything else, wherever the focus is
  useEffect(() => {
    if (!shown || !view) return;
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      close();
    };
    const heard = [window, ...view.renderer.getContents().map(({ doc }) => doc)].filter(Boolean) as (Window | Document)[];
    for (const at of heard) at.addEventListener("keydown", key as EventListener, true);
    return () => {
      for (const at of heard) at.removeEventListener("keydown", key as EventListener, true);
    };
  }, [shown, view, close]);

  // over its call or under it, where there is more room; on the whole page in a low window
  useLayoutEffect(() => {
    const element = box.current;
    const stage = element?.parentElement;
    if (!shown || !element || !stage) return;
    const { clientWidth, clientHeight } = stage;
    const call = shown.box ?? { left: 0, right: clientWidth, top: clientHeight, bottom: clientHeight };
    element.style.maxHeight = "";
    const [over, under] = [call.top - 2 * GAP, clientHeight - call.bottom - 2 * GAP];
    const tall = element.offsetHeight;
    const room = Math.max(over, under);
    const high = Math.min(tall, room >= Math.min(tall, LOW) ? room : clientHeight - 2 * GAP);
    const top = high > room ? GAP : tall <= under || under >= over ? call.bottom + GAP : call.top - GAP - high;
    element.style.maxHeight = `${high}px`;
    element.style.top = `${Math.max(GAP, top)}px`;
    element.style.left = `${Math.max(GAP, Math.min((call.left + call.right - element.offsetWidth) / 2, clientWidth - element.offsetWidth - GAP))}px`;
  }, [shown]);
  useEffect(() => {
    if (shown) box.current?.focus({ preventScroll: true });
  }, [shown]);

  if (!shown) return null;
  const { note, href } = shown;
  const go = (to: string) => {
    setOpen(null);
    void goTo(to);
  };
  const font = look.font === "book" ? FONT_FACES.literata.stack : FONT_FACES[look.font].stack;
  return (
    <>
      {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- a click beside the note closes it, Escape does from the keyboard */}
      <div className="reading-footnote-beside" onClick={close} />
      <div className="reading-panel reading-footnote" role="dialog" aria-label={t("reader.footnote.label")} tabIndex={-1} ref={box}>
        <div className="reading-footnote-text" lang={note.lang} dir={note.dir ?? "auto"} style={{ fontFamily: font, fontSize: `${Math.min(24, Math.round(look.size * 0.145))}px` }}>
          {note.pieces.map((piece, n) => (
            <Fragment key={n}>{draw(piece, n, go)}</Fragment>
          ))}
        </div>
        <div className="reading-footnote-end">
          {note.hidden ? null : (
            <button type="button" className="secondary" onClick={() => go(href)}>
              {t("reader.footnote.go")}
            </button>
          )}
          <button type="button" className="secondary reading-footnote-close" onClick={close} aria-label={t("reader.footnote.close")} title={t("reader.footnote.close")}>
            <span aria-hidden="true">×</span>
          </button>
        </div>
      </div>
    </>
  );
}
