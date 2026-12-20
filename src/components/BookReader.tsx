import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Book } from "../types";
import type { Relocation, TocItem, View as FoliateView } from "../vendor/foliate-js/view.js";
import { errorMessage } from "../library";
import { readAsPages } from "../pageBook";
import { sayAgain, sayFailed } from "../messages";
import { FONTS, FONT_FACES, MARGINS, PAPERS, SIZE_MAX, SIZE_MIN, SIZE_STEP, SPACINGS, guardBook, readableFormat, readingFileName, type ReadingLook, type ReadingPlace } from "../reading";
import { MARGIN_LAYOUT, fontFaces, pageStyles } from "../readingPage";

interface Props {
  book: Book;
  /** Where the book was left, read once when it opens. */
  place: ReadingPlace | null;
  look: ReadingLook;
  onLook: (look: ReadingLook) => void;
  /** The page changed: the place to remember. */
  onPlace: (place: ReadingPlace) => void;
  /** The book's card now says "reading" or "read". */
  onBookChanged: (book: Book) => void;
  /** The menu and the tabs are hidden: only the book shows. */
  wide: boolean;
  onWide: (wide: boolean) => void;
  onClose: () => void;
  /**
   * The book's tab is the one shown. A book left for the library (or another tab) stays open,
   * hidden, at its page: coming back shows it at once, with nothing read again.
   */
  shown: boolean;
}

/**
 * Pages turned forward before Armarius notes on the book's card that it is being read: leafing
 * through a book to see what it is (two books that look the same, say) is not reading it.
 */
const TURNS_TO_COUNT = 10;

/**
 * The engine counts a book in "places" of 1,500 bytes of its files. A page of a printed novel
 * holds nearly twice as much (about 2,000 letters, plus what marks the paragraphs): with this,
 * a novel of 650 printed pages counts about 600 here.
 */
const PLACES_A_PAGE = 1.8;

/**
 * The whole screen, or the window again: the window itself in Armarius, the page in a browser
 * (while developing). Says whether the whole screen is taken.
 */
async function wholeScreen(on: boolean): Promise<boolean> {
  if (isTauri()) {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setFullscreen(on);
    return on;
  }
  if (on && !document.fullscreenElement) await document.documentElement.requestFullscreen?.();
  if (!on && document.fullscreenElement) await document.exitFullscreen?.();
  return on;
}

const typing = (target: EventTarget | null) => target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));

/**
 * A book of the library, read here: one page at a time on paper that looks like an e-ink
 * screen. The place reached is remembered at every page; nothing in the library changes, except
 * the card's "reading / read" once the book is really being read.
 */
export function BookReader({ book, place, look, onLook, onPlace, onBookChanged, wide, onWide, onClose, shown: showing }: Props) {
  const { t, i18n } = useTranslation();
  const [format] = useState(() => readableFormat(book, place?.format));
  const [status, setStatus] = useState<"opening" | "ready" | "failed">("opening");
  const [error, setError] = useState<unknown>(null);
  const [toc, setToc] = useState<TocItem[]>([]);
  const [fixed, setFixed] = useState(false);
  const [rtl, setRtl] = useState(false);
  const [at, setAt] = useState<{ fraction: number; label: string; href: string | null; page?: [number, number]; ofBook?: [number, number]; ofChapter?: [number, number] }>({
    fraction: place?.fraction ?? 0,
    label: "",
    href: null,
  });
  const [seek, setSeek] = useState<number | null>(null);
  const [panel, setPanel] = useState<"contents" | "look" | null>(null);
  const [canBack, setCanBack] = useState(false);
  /** The whole screen is taken (F11); with the menu hidden or not before it, to be put back. */
  const [full, setFull] = useState<{ wideBefore: boolean } | null>(null);
  const host = useRef<HTMLDivElement>(null);
  /** The panel open (the contents or the display), and the button that opened it, for the keyboard. */
  const panelBox = useRef<HTMLElement | null>(null);
  const panelOpener = useRef<HTMLButtonElement | null>(null);
  const stage = useRef<HTMLDivElement>(null);
  const view = useRef<FoliateView | null>(null);
  const started = useRef(place);
  const turns = useRef(0);
  const fraction = useRef(place?.fraction ?? 0);
  const marked = useRef(-1);
  const wheeled = useRef(0);
  const seeking = useRef<number | undefined>(undefined);

  /** Next or previous page; pages turned forward are counted as reading. */
  const turn = (by: 1 | -1) => {
    const shown = view.current;
    if (!shown) return;
    if (by > 0) turns.current += 1;
    // (a page that cannot be turned is said once, not at each key pressed)
    (by > 0 ? shown.next() : shown.prev()).then(
      () => sayAgain("reading.turn"),
      (e) => sayFailed(t("said.pageNotTurned"), e, { once: "reading.turn", about: book.title }),
    );
  };
  /** The page on that side of the one shown (a book in Arabic or Hebrew goes the other way). */
  const side = (to: "left" | "right") => turn((to === "right") !== rtl ? 1 : -1);

  /** Notes on the card how far the book was read, once it is really being read. */
  const mark = () => {
    if (turns.current < TURNS_TO_COUNT) return;
    const percent = Math.round(fraction.current * 100);
    if (percent === marked.current) return;
    marked.current = percent;
    invoke<Book>("book_mark_reading", { id: book.id, percent })
      .then((changed) => {
        latest.current.onBookChanged(changed);
        sayAgain("reading.mark");
      })
      .catch((e) => sayFailed(t("said.readingNotMarked"), e, { once: "reading.mark", about: book.title }));
  };

  /** F11: the whole screen, the menu and the tabs hidden; F11 or Escape again: the window as it was. */
  const toggleFull = () => {
    const was = full;
    setFull(was ? null : { wideBefore: wide });
    if (!was) onWide(true);
    else onWide(was.wideBefore);
    wholeScreen(!was).catch((e) => {
      // (the system refused: the window stays as it is, the menu as it was)
      setFull(null);
      if (!was) onWide(wide);
      sayFailed(t("said.fullScreenRefused"), e, { once: "reading.full" });
    });
  };

  const onKey = (e: KeyboardEvent) => {
    // (a book kept open behind the library hears nothing)
    if (!showing) return;
    if (e.key === "F11" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      toggleFull();
      return;
    }
    if (e.ctrlKey || e.altKey || e.metaKey || typing(e.target)) return;
    // (the space bar presses the button it is on)
    if (e.key === " " && e.target instanceof HTMLElement && e.target.closest("button, a")) return;
    if (e.key === "Escape") {
      if (panel) {
        setPanel(null);
        // (the focus was in the panel: it goes back to the button that opened it)
        if (document.activeElement?.closest(".reading-panel")) panelOpener.current?.focus();
      } else if (full) toggleFull();
      else if (wide) onWide(false);
      else return;
    } else if (e.target instanceof Element && e.target.closest(".reading-panel")) {
      // (in a panel the arrows, the page keys and the space bar scroll it, as anywhere else)
      return;
    } else if (e.key === "ArrowLeft") side("left");
    else if (e.key === "ArrowRight") side("right");
    else if (e.key === "PageDown" || e.key === "ArrowDown" || (e.key === " " && !e.shiftKey)) turn(1);
    else if (e.key === "PageUp" || e.key === "ArrowUp" || (e.key === " " && e.shiftKey)) turn(-1);
    else return;
    e.preventDefault();
  };
  const onWheel = (e: WheelEvent) => {
    // Ctrl and the wheel: larger or smaller letters, as a zoom (not for a comic's fixed pages)
    if (e.ctrlKey) {
      e.preventDefault();
      // eslint-disable-next-line react-hooks/purity -- in the wheel's handler, not while drawing
      const now = performance.now();
      if (fixed || Math.abs(e.deltaY) < 1 || now - wheeled.current < 120) return;
      wheeled.current = now;
      const size = Math.min(SIZE_MAX, Math.max(SIZE_MIN, lookNow.current.size + (e.deltaY < 0 ? SIZE_STEP : -SIZE_STEP)));
      if (size !== lookNow.current.size) onLook({ ...lookNow.current, size });
      return;
    }
    // (with the contents open, the wheel moves through the contents)
    if (panel || Math.abs(e.deltaY) < Math.abs(e.deltaX) || Math.abs(e.deltaY) < 4) return;
    // eslint-disable-next-line react-hooks/purity -- in the wheel's handler, not while drawing
    const now = performance.now();
    if (now - wheeled.current < 260) return;
    wheeled.current = now;
    turn(e.deltaY > 0 ? 1 : -1);
  };
  /** A click near an edge of the page turns it; in the middle, the text is left to the reader. */
  const onPageClick = (e: MouseEvent, doc: Document) => {
    const target = e.target as Element | null;
    const frame = doc.defaultView?.frameElement;
    if (!stage.current || !frame || target?.closest?.("a[href]") || !(doc.getSelection()?.isCollapsed ?? true)) return;
    const box = stage.current.getBoundingClientRect();
    const share = (frame.getBoundingClientRect().left + e.clientX - box.left) / Math.max(1, box.width);
    if (share < 0.25) side("left");
    else if (share > 0.75) side("right");
  };

  // what the listeners set once on the book's pages call: always the handlers of this drawing
  const latest = useRef({ onKey, onWheel, onPageClick, onPlace, onBookChanged, mark });
  // eslint-disable-next-line react-hooks/refs -- the latest handlers, for the listeners set up once: written at each drawing on purpose
  latest.current = { onKey, onWheel, onPageClick, onPlace, onBookChanged, mark };
  // a panel opened takes the focus, so that the keyboard scrolls it and goes through it at once
  useEffect(() => {
    if (panel) panelBox.current?.focus({ preventScroll: true });
  }, [panel]);
  const lookNow = useRef(look);
  // eslint-disable-next-line react-hooks/refs -- the latest look, for the book's frame set up once: written at each drawing on purpose
  lookNow.current = look;

  /** Size of a line and number of pages; the styles of the page itself. */
  const dress = (shown: FoliateView, with_: ReadingLook) => {
    const renderer = shown.renderer;
    renderer.setAttribute("max-column-count", String(with_.pages));
    const white = MARGIN_LAYOUT[with_.margins];
    renderer.setAttribute("max-inline-size", `${Math.round(white.line * with_.size)}px`);
    renderer.setAttribute("gap", white.gap);
    renderer.setAttribute("margin", white.margin);
    renderer.setStyles?.(pageStyles(with_));
  };

  // the book opens once: its file is read, its pages are shown where it was left
  useEffect(() => {
    let closed = false;
    let shown: FoliateView | null = null;
    let saving: number | undefined;
    let marking: number | undefined;
    let pending: ReadingPlace | null = null;
    const flush = () => {
      window.clearTimeout(saving);
      if (pending) latest.current.onPlace(pending);
      pending = null;
    };
    (async () => {
      try {
        if (!format) throw { code: "bookFileMissing", detail: book.formats.join(", ") };
        const [{ makeBook }, bytes] = await Promise.all([import("../vendor/foliate-js/view.js"), invoke<ArrayBuffer>("book_file", { id: book.id, format })]);
        const opened = await makeBook(new File([bytes], readingFileName(format)));
        if (closed || !host.current) return;
        guardBook(opened);
        // an EPUB of pages that does not say so (a comic passed through calibre): read as pages
        if (format === "EPUB" || format === "KEPUB") await readAsPages(opened);
        if (closed || !host.current) return;
        shown = document.createElement("foliate-view") as FoliateView;
        host.current.replaceChildren(shown);
        shown.addEventListener("relocate", (e) => {
          const detail = (e as CustomEvent<Relocation>).detail;
          const part = Number.isFinite(detail.fraction) ? Math.min(1, Math.max(0, detail.fraction as number)) : 0;
          fraction.current = part;
          // pages of the whole book: a page is a fixed amount of text, as in a printed book, so
          // its number does not change with the size of the window or of the letters; pages of
          // the chapter: the pages as they are laid out now
          const inChapter =
            shown?.renderer.pages && shown.renderer.pages > 2 ? ([Math.min(Math.max(1, shown.renderer.page ?? 1), shown.renderer.pages - 2), shown.renderer.pages - 2] as [number, number]) : undefined;
          setAt({
            fraction: part,
            label: detail.tocItem?.label?.trim() ?? "",
            href: detail.tocItem?.href ?? null,
            page: detail.section ? [detail.section.current + 1, detail.section.total] : undefined,
            ofBook:
              detail.location && detail.location.total > 0
                ? [Math.min(Math.floor(detail.location.current / PLACES_A_PAGE) + 1, Math.ceil(detail.location.total / PLACES_A_PAGE)), Math.max(1, Math.ceil(detail.location.total / PLACES_A_PAGE))]
                : undefined,
            ofChapter: inChapter,
          });
          pending = { format, cfi: detail.cfi ?? null, fraction: part };
          window.clearTimeout(saving);
          saving = window.setTimeout(flush, 400);
          window.clearTimeout(marking);
          marking = window.setTimeout(() => latest.current.mark(), part >= 0.99 ? 1500 : 20000);
        });
        shown.addEventListener("load", (e) => {
          const { doc } = (e as CustomEvent<{ doc: Document }>).detail;
          // (while developing: the page shown, for a test to look at)
          if (import.meta.env.DEV) (window as unknown as { __readingPage?: Document }).__readingPage = doc;
          doc.addEventListener("keydown", (event) => latest.current.onKey(event));
          doc.addEventListener("wheel", (event) => latest.current.onWheel(event), { passive: false });
          doc.addEventListener("click", (event) => latest.current.onPageClick(event, doc));
        });
        // (a link to a website inside a book opens nothing here)
        shown.addEventListener("external-link", (e) => e.preventDefault());
        shown.history.addEventListener("index-change", () => setCanBack(!!shown?.history.canGoBack));
        await shown.open(opened);
        if (closed) return;
        view.current = shown;
        setToc(opened.toc ?? []);
        setFixed(shown.isFixedLayout);
        setRtl(opened.dir === "rtl");
        dress(shown, lookNow.current);
        const left = started.current;
        const exact = left && left.format === format ? left.cfi : null;
        // (a book never opened starts at its very first page: its cover, as on an e-reader)
        if (exact || !left || left.fraction <= 0) await shown.init({ lastLocation: exact, showTextStart: false });
        else await shown.goToFraction(left.fraction);
        // the place could not be found again (the file changed): the part read is used instead
        if (exact && !shown.lastLocation && left) await shown.goToFraction(left.fraction);
        if (!closed) setStatus("ready");
      } catch (e) {
        if (!closed) {
          console.error("book could not be opened", e);
          setError(e);
          setStatus("failed");
        }
      }
    })();
    return () => {
      closed = true;
      window.clearTimeout(marking);
      flush();
      latest.current.mark();
      view.current = null;
      try {
        shown?.close();
      } catch {
        // a book half opened has nothing to close
      }
      shown?.remove();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the book and its format do not change while the tab is open
  }, [book.id, format]);

  // the whole screen is left with the book: when another tab or the library is shown, or the tab closed
  const fullNow = useRef(full);
  // eslint-disable-next-line react-hooks/refs -- the latest state, for the clean-up when the tab closes
  fullNow.current = full;
  useEffect(() => {
    if (!showing && fullNow.current) {
      setFull(null);
      void wholeScreen(false).catch(() => {});
    }
  }, [showing]);
  useEffect(
    () => () => {
      if (fullNow.current) void wholeScreen(false).catch(() => {});
    },
    [],
  );
  // a browser's own way out of the whole screen (Escape, while developing) is followed
  useEffect(() => {
    const left = () => {
      if (!document.fullscreenElement && fullNow.current && !isTauri()) {
        onWide(fullNow.current.wideBefore);
        setFull(null);
      }
    };
    document.addEventListener("fullscreenchange", left);
    return () => document.removeEventListener("fullscreenchange", left);
  }, [onWide]);

  // the look chosen applies at once, and to every book
  useEffect(() => {
    if (status === "ready" && view.current) dress(view.current, look);
  }, [look, status]);

  // the wheel over the stage, outside the page itself (not passive: Ctrl and the wheel must not zoom the window)
  useEffect(() => {
    const element = stage.current;
    if (!element) return;
    const wheel = (e: WheelEvent) => latest.current.onWheel(e);
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  }, []);

  // the typefaces offered, for their names in the choice of typeface (the pages get their own)
  useEffect(() => {
    if (document.getElementById("reading-fonts")) return;
    const style = document.createElement("style");
    style.id = "reading-fonts";
    style.textContent = fontFaces();
    document.head.append(style);
  }, []);

  // the keyboard turns the pages wherever the pointer is
  useEffect(() => {
    const key = (e: KeyboardEvent) => latest.current.onKey(e);
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const percent = new Intl.NumberFormat(i18n.language, { style: "percent" }).format(seek ?? at.fraction);
  const size = new Intl.NumberFormat(i18n.language, { style: "percent" }).format(look.size / 100);
  // a comic names its pages after their files: their number says more
  const nf = new Intl.NumberFormat(i18n.language);
  const where = fixed && at.page ? `${nf.format(at.page[0])} / ${nf.format(at.page[1])}` : at.label;
  const counted = fixed || seek !== null ? undefined : look.numbers === "chapter" ? (at.ofChapter ?? at.ofBook) : at.ofBook;
  const pageText = !counted ? "" : t(look.numbers === "chapter" && at.ofChapter ? "reading.pageOfChapter" : "reading.pageOf", { page: nf.format(counted[0]), total: nf.format(counted[1]) });

  const goTo = (item: TocItem) => {
    setPanel(null);
    view.current?.goTo(item.href).catch((e) => sayFailed(t("said.notReached"), e, { about: book.title }));
  };
  const contents = (items: TocItem[], depth: number) => (
    <ul className={depth ? "reading-toc reading-toc-sub" : "reading-toc"}>
      {items.map((item, n) => (
        <li key={`${depth}-${n}-${item.href}`}>
          <button type="button" className="reading-toc-item" aria-current={item.href === at.href ? "true" : undefined} onClick={() => goTo(item)}>
            <bdi>{item.label?.trim() || "—"}</bdi>
          </button>
          {item.subitems?.length ? contents(item.subitems, depth + 1) : null}
        </li>
      ))}
    </ul>
  );

  return (
    <div className="reading">
      <header className="reading-bar">
        <div className="reading-tools">
          <button
            type="button"
            className="secondary"
            aria-pressed={panel === "contents"}
            onClick={(e) => {
              panelOpener.current = e.currentTarget;
              setPanel((open) => (open === "contents" ? null : "contents"));
            }}
            disabled={status !== "ready"}
          >
            {t("reading.contents")}
          </button>
          {canBack ? (
            <button type="button" className="secondary" onClick={() => view.current?.history.back()}>
              {t("reading.back")}
            </button>
          ) : null}
        </div>
        <p className="reading-title">
          <strong>
            <bdi>{book.title}</bdi>
          </strong>
          {book.authors.length ? (
            <span className="muted">
              {" "}
              · <bdi>{book.authors.join(", ")}</bdi>
            </span>
          ) : null}
        </p>
        <div className="reading-tools">
          <button
            type="button"
            className="secondary"
            aria-pressed={panel === "look"}
            onClick={(e) => {
              panelOpener.current = e.currentTarget;
              setPanel((open) => (open === "look" ? null : "look"));
            }}
          >
            {t("reading.look")}
          </button>
          {full ? null : (
            <button type="button" className="secondary" aria-pressed={wide} onClick={() => onWide(!wide)}>
              {wide ? t("reading.showMenu") : t("reading.hideMenu")}
            </button>
          )}
          <button type="button" className="secondary" aria-pressed={!!full} aria-keyshortcuts="F11" title={`${t("reading.fullScreen")} (F11)`} onClick={toggleFull}>
            {t("reading.fullScreen")}
          </button>
        </div>
      </header>

      <div className="reading-stage" data-paper={look.paper} data-fixed={fixed || undefined} data-format={format?.toLowerCase()} ref={stage}>
        <div className="reading-page" ref={host} />
        {status === "opening" ? (
          <p className="reading-note" role="status">
            {t("reading.opening")}
          </p>
        ) : null}
        {status === "failed" ? (
          <div className="reading-note" role="alert">
            <p>
              <strong>{t("reading.failed")}</strong>
            </p>
            <p>{t("reading.failedHint")}</p>
            <p className="small" dir="auto">
              {error && typeof error === "object" && "code" in error ? errorMessage(error) : String((error as Error | null)?.message ?? error ?? "")}
            </p>
            <button type="button" className="secondary" onClick={onClose}>
              {t("reading.close")}
            </button>
          </div>
        ) : null}
        {status === "ready" ? (
          <>
            <button
              type="button"
              className="reading-turn reading-turn-left"
              onClick={() => side("left")}
              aria-label={rtl ? t("reading.nextPage") : t("reading.previousPage")}
              title={rtl ? t("reading.nextPage") : t("reading.previousPage")}
            >
              <span aria-hidden="true">‹</span>
            </button>
            <button
              type="button"
              className="reading-turn reading-turn-right"
              onClick={() => side("right")}
              aria-label={rtl ? t("reading.previousPage") : t("reading.nextPage")}
              title={rtl ? t("reading.previousPage") : t("reading.nextPage")}
            >
              <span aria-hidden="true">›</span>
            </button>
          </>
        ) : null}
        {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- the shade under a panel: a click there closes it, Escape does from the keyboard */}
        {panel ? <div className="reading-shade" onClick={() => setPanel(null)} /> : null}
        {panel === "contents" ? (
          <nav className="reading-panel reading-contents" aria-label={t("reading.contents")} tabIndex={-1} ref={(element) => void (panelBox.current = element)}>
            {toc.length ? contents(toc, 0) : <p className="muted">{t("reading.noContents")}</p>}
          </nav>
        ) : null}
        {panel === "look" ? (
          <div className="reading-panel reading-look" role="group" aria-label={t("reading.look")} tabIndex={-1} ref={(element) => void (panelBox.current = element)}>
            <div className="reading-choice">
              <span className="foot-label">{t("reading.paper")}</span>
              <div className="chips" role="radiogroup" aria-label={t("reading.paper")}>
                {PAPERS.map((paper) => (
                  <button key={paper} type="button" role="radio" className="chip" aria-checked={look.paper === paper} onClick={() => onLook({ ...look, paper })}>
                    {t(`reading.papers.${paper}`)}
                  </button>
                ))}
              </div>
            </div>
            {fixed ? (
              <p className="muted small">{t("reading.fixedNote")}</p>
            ) : (
              <>
                <div className="reading-choice">
                  <span className="foot-label">{t("reading.size")}</span>
                  <div className="reading-size">
                    <button
                      type="button"
                      className="secondary"
                      onClick={() => onLook({ ...look, size: look.size - SIZE_STEP })}
                      disabled={look.size <= SIZE_MIN}
                      aria-label={t("reading.smaller")}
                      title={t("reading.smaller")}
                    >
                      <span aria-hidden="true">A−</span>
                    </button>
                    <span aria-live="polite">{size}</span>
                    <button
                      type="button"
                      className="secondary"
                      onClick={() => onLook({ ...look, size: look.size + SIZE_STEP })}
                      disabled={look.size >= SIZE_MAX}
                      aria-label={t("reading.larger")}
                      title={t("reading.larger")}
                    >
                      <span aria-hidden="true">A+</span>
                    </button>
                  </div>
                  <span className="muted small">{t("reading.sizeWheel")}</span>
                </div>
                <div className="reading-choice">
                  <span className="foot-label">{t("reading.margins")}</span>
                  <div className="chips" role="radiogroup" aria-label={t("reading.margins")}>
                    {MARGINS.map((margins) => (
                      <button key={margins} type="button" role="radio" className="chip" aria-checked={look.margins === margins} onClick={() => onLook({ ...look, margins })}>
                        {t(`reading.marginsOf.${margins}`)}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="reading-choice">
                  <span className="foot-label">{t("reading.spacing")}</span>
                  <div className="chips" role="radiogroup" aria-label={t("reading.spacing")}>
                    {SPACINGS.map((spacing) => (
                      <button key={spacing} type="button" role="radio" className="chip" aria-checked={look.spacing === spacing} onClick={() => onLook({ ...look, spacing })}>
                        {t(`reading.spacingOf.${spacing}`)}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="reading-choice">
                  <span className="foot-label">{t("reading.font")}</span>
                  <div className="chips" role="radiogroup" aria-label={t("reading.font")}>
                    {FONTS.map((font) => (
                      <button
                        key={font}
                        type="button"
                        role="radio"
                        className="chip"
                        aria-checked={look.font === font}
                        onClick={() => onLook({ ...look, font })}
                        style={font === "book" ? undefined : { fontFamily: FONT_FACES[font].stack }}
                      >
                        {font === "book" ? t("reading.fonts.book") : FONT_FACES[font].name}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="reading-choice">
                  <span className="foot-label">{t("reading.pageNumbers")}</span>
                  <div className="chips" role="radiogroup" aria-label={t("reading.pageNumbers")}>
                    {(["book", "chapter"] as const).map((numbers) => (
                      <button key={numbers} type="button" role="radio" className="chip" aria-checked={look.numbers === numbers} onClick={() => onLook({ ...look, numbers })}>
                        {t(numbers === "book" ? "reading.numbersBook" : "reading.numbersChapter")}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="reading-choice">
                  <span className="foot-label">{t("reading.pages")}</span>
                  <div className="chips" role="radiogroup" aria-label={t("reading.pages")}>
                    {([1, 2] as const).map((pages) => (
                      <button key={pages} type="button" role="radio" className="chip" aria-checked={look.pages === pages} onClick={() => onLook({ ...look, pages })}>
                        {t(pages === 1 ? "reading.onePage" : "reading.twoPages")}
                      </button>
                    ))}
                  </div>
                </div>
              </>
            )}
          </div>
        ) : null}
      </div>

      <footer className="reading-foot">
        <span className="reading-chapter muted small">
          <bdi>{where}</bdi>
        </span>
        <input
          type="range"
          className="reading-progress"
          min={0}
          max={1000}
          value={Math.round((seek ?? at.fraction) * 1000)}
          aria-label={t("reading.position")}
          aria-valuetext={percent}
          disabled={status !== "ready"}
          onChange={(e) => {
            const to = Number(e.currentTarget.value) / 1000;
            setSeek(to);
            window.clearTimeout(seeking.current);
            seeking.current = window.setTimeout(() => {
              view.current
                ?.goToFraction(to)
                .catch((e) => sayFailed(t("said.notReached"), e, { about: book.title }))
                .finally(() => setSeek(null));
            }, 180);
          }}
        />
        <span className="reading-percent small">{pageText ? `${pageText} · ${percent}` : percent}</span>
      </footer>
    </div>
  );
}

export default BookReader;
