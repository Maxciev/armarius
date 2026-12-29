import { Fragment, createElement, useCallback, useLayoutEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import { noteType } from "./beside";
import { callOf, noteOf, type Note, type Piece } from "./footnotes";
import { NoteBeside } from "./NoteBeside";
import type { Passage, Reader } from "./reader";
import { boxOf } from "./usePassage";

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
  const latest = useLatest({ panel, look, goTo });
  const shown = open && open.panel === panel && open.look === look ? open : null;

  // (before the page is painted: the first call pressed is heard)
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

  if (!shown) return null;
  const { note, href } = shown;
  const go = (to: string) => {
    setOpen(null);
    void goTo(to);
  };
  return (
    <NoteBeside
      key={href}
      view={view}
      box={shown.box}
      label={t("reader.footnote.label")}
      close="reader.footnote.close"
      onClose={close}
      end={
        note.hidden ? null : (
          <button type="button" className="secondary" onClick={() => go(href)}>
            {t("reader.footnote.go")}
          </button>
        )
      }
    >
      <div className="reading-footnote-text" lang={note.lang} dir={note.dir ?? "auto"} style={noteType(look)}>
        {note.pieces.map((piece, n) => (
          <Fragment key={n}>{draw(piece, n, go)}</Fragment>
        ))}
      </div>
    </NoteBeside>
  );
}
