import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useForFinger, useHand } from "../narrow";
import { onPhone } from "../phone";
import type { Book } from "../types";
import { errorMessage } from "../library";
import type { BookLook, ReadingLook, ReadingPlace, ReadingStart } from "../reading";
import { Bar } from "../reader/Bar";
import { Foot } from "../reader/Foot";
import { readPartsAhead } from "../reader/late";
import { Panel } from "../reader/Panel";
import { offeredFor, PassageBar } from "../reader/PassageBar";
import type { Reader } from "../reader/reader";
import { TOOLS, type ReaderTool } from "../reader/tools";
import { useEngine } from "../reader/useEngine";
import { useFinger } from "../reader/useFinger";
import { useFullScreen } from "../reader/useFullScreen";
import { useKeys } from "../reader/useKeys";
import { usePassage } from "../reader/usePassage";
import { usePointer } from "../reader/usePointer";
import { usePull } from "../reader/usePull";

interface Props {
  book: Book;
  /** The format it is read in (`readableFormat`), the same while the tab is open; null when it has none the reader shows. */
  format: string | null;
  /** Where the book was left, read once when it opens. */
  place: ReadingPlace | null;
  /** Where it is asked to be opened, or to go when it is open; null once it went there (`onArrived`). */
  start: ReadingStart | null;
  onArrived: () => void;
  look: ReadingLook;
  onLook: (look: ReadingLook) => void;
  /** What was chosen for this book alone, when its pages do not flow. */
  own?: BookLook;
  onOwn?: (own: BookLook) => void;
  /** The page changed: the place to remember. */
  onPlace: (place: ReadingPlace) => void;
  /** The book is closed at a place it was asked to be opened at and that was only looked at. */
  onAway?: (place: ReadingPlace) => void;
  /** The book's card now says "reading" or "read". */
  onBookChanged: (book: Book) => void;
  /** The menu and the tabs are hidden: only the book shows. */
  wide: boolean;
  onWide: (wide: boolean) => void;
  onClose: () => void;
  /** Back to the library, the book left open: a phone's way out, where the tabs and the menu are not seen from a book. */
  onLeave?: () => void;
  /**
   * The book's tab is the one shown. A book left for the library (or another tab) stays open,
   * hidden, at its page: coming back shows it at once, with nothing read again.
   */
  shown: boolean;
}

const AS_IT_IS: BookLook = {};
const unkept = () => {};

/**
 * A book of the library, read here: one page at a time on paper that looks like an e-ink
 * screen. The place reached is remembered at every page; nothing in the library changes, except
 * the card's "reading / read" once the book is really being read.
 *
 * It holds the stage and what is open over it; the engine, the keys, the bar, the foot and the
 * tools are each a file of `src/reader/`. A tool is added there, in `tools.ts`, not here.
 */
export function BookReader({
  book,
  format,
  place,
  start: asking,
  onArrived,
  look,
  onLook,
  own = AS_IT_IS,
  onOwn = unkept,
  onPlace,
  onAway,
  onBookChanged,
  wide,
  onWide,
  onClose,
  onLeave = unkept,
  shown: showing,
}: Props) {
  const { t } = useTranslation();
  // (kept once gone to: its words are for a tool)
  const [start, setStart] = useState(asking);
  if (asking && asking !== start) setStart(asking);
  const { host, status, error, view, toc, fixed, rtl, at, canBack, arrived, scrolled, turn, line, side, arrow, goTo, hear } = useEngine({
    book,
    format,
    place,
    look,
    own,
    start,
    onArrived,
    onPlace,
    onAway,
    onBookChanged,
  });
  // on a phone the page has the whole window: the bar and the foot are laid over it, and leave it
  // as a page is turned; a tap in the middle brings them back, or puts them away
  const phone = onPhone();
  const [hand, forFinger] = [useHand(), useForFinger()];
  const [bars, setBars] = useState(true);
  const [full, toggleFull] = useFullScreen({ wide, onWide, showing });
  const [panel, setPanel] = useState<string | null>(null);
  const [kept, setKept] = useState<Reader["kept"]>({});
  const [keep] = useState<Reader["keep"]>(() => (tool: string, value: unknown) => setKept((all) => ({ ...all, [tool]: value })));
  const stage = useRef<HTMLDivElement>(null);
  /** The panel open, and what had the focus when it opened, for the keyboard. */
  const panelBox = useRef<HTMLElement | null>(null);
  const panelOpener = useRef<HTMLElement | null>(null);

  const ready = status === "ready";
  const reader: Reader = {
    book,
    onBook: onBookChanged,
    format,
    view,
    ready,
    toc,
    fixed,
    shown: showing,
    rtl,
    at,
    look,
    onLook,
    own,
    onOwn,
    start: arrived,
    panel,
    open: setPanel,
    goTo,
    turn,
    kept,
    keep,
  };
  const tools = TOOLS.filter((tool) => tool.offered?.(reader) ?? true);
  const opened = tools.find((tool) => tool.panel && tool.name === panel);
  const [passage, leavePassage] = usePassage({ hear, view, stage, offered: tools.some((tool) => offeredFor(tool, reader).length > 0) });
  // (what is offered for a passage is where the bar and the foot would be)
  if (phone && passage && bars) setBars(false);

  /** A tool's button or key: its panel, or what it does. Its button closes the panel too. */
  const use = (tool: ReaderTool, button?: HTMLButtonElement) => {
    if (!ready && !tool.early) return;
    if (!tool.panel) return tool.act?.(reader);
    if (button) panelOpener.current = button;
    else if (!panel) panelOpener.current = document.activeElement as HTMLElement | null;
    // (its key again, in the page: back to its box, where it has one)
    if (!button && panel === tool.name) (panelBox.current?.querySelector<HTMLElement>("input[type='search']") ?? panelBox.current)?.focus({ preventScroll: true });
    setPanel(button && panel === tool.name ? null : tool.name);
  };
  const escape = () => {
    if (opened) {
      setPanel(null);
      // (the focus was in the panel: it goes back to the button that opened it)
      if (document.activeElement?.closest(".reading-panel")) panelOpener.current?.focus();
    } else if (passage) leavePassage();
    else if (full) toggleFull();
    else if (phone && !bars) setBars(true);
    else if (wide) onWide(false);
    else return false;
    return true;
  };
  useKeys({ hear, showing, tools, onTool: use, onFull: phone ? unkept : toggleFull, onClose, onEscape: escape, arrow, turn, line });
  const onTurned = () => setBars(false);
  const finger = useFinger({ hear, view, stage, side, turn, onTurned });
  // (a computer's window as narrow as a phone, its screen touched: the menu and the tabs step aside)
  const onTap = () => (phone ? setBars(!bars) : hand && !full && onWide(!wide));
  usePull({ hear, view, stage });
  usePointer({ finger, onTap, onTurned, hear, view, stage, look, onLook, own, onOwn, fixed, scrolled, panel: !!opened && !opened.panel?.beside, side, turn, line });

  useEffect(readPartsAhead, []);
  // a panel opened takes the focus, so that the keyboard scrolls it and goes through it at once
  // (one that stays beside the page takes it by itself)
  const takesFocus = !!opened && !opened.panel?.beside;
  useEffect(() => {
    if (panel && takesFocus) panelBox.current?.focus({ preventScroll: true });
  }, [panel, takesFocus]);

  return (
    <div className={phone ? "reading reading-hand" : "reading"} data-bars={phone && !bars ? "away" : undefined}>
      <Bar reader={reader} tools={tools} onUse={use} canBack={canBack} wide={wide} onWide={onWide} full={full} onFull={toggleFull} onLeave={phone ? onLeave : undefined} />
      {phone && !bars ? (
        // (what a tap does, for who does not see the page: a screen reader finds it)
        <button type="button" className="sr-only" onClick={() => setBars(true)}>
          {t("reading.showMenu")}
        </button>
      ) : null}

      <div className="reading-stage" data-paper={look.paper} data-fixed={fixed || undefined} data-moved={(fixed && !!own.fit) || undefined} data-format={format?.toLowerCase()} ref={stage}>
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
        {ready && !scrolled ? (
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
        {ready ? tools.map(({ name, over: Over }) => (Over ? <Over key={name} reader={reader} /> : null)) : null}
        {passage ? <PassageBar passage={passage} reader={reader} tools={tools} docked={forFinger && passage.touch} onDone={leavePassage} /> : null}
        {opened ? <Panel tool={opened} reader={reader} boxRef={panelBox} /> : null}
      </div>

      <Foot reader={reader} />
    </div>
  );
}

export default BookReader;
