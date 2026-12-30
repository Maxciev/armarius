import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { chord } from "../keys";
import { onMac } from "../mac";
import { useMoreAcross } from "../narrow";
import type { Reader } from "./reader";
import type { ReaderTool, ToolKey } from "./tools";

interface Props {
  reader: Reader;
  /** The tools this book is offered. */
  tools: readonly ReaderTool[];
  /** A tool's button was pressed: its panel, or what it does. */
  onUse: (tool: ReaderTool, button: HTMLButtonElement) => void;
  canBack: boolean;
  /** The menu and the tabs are hidden; the whole screen is taken. */
  wide: boolean;
  onWide: (wide: boolean) => void;
  full: boolean;
  onFull: () => void;
  /** On a phone: back to the library. There, what hides the menu and takes the whole screen is a tap on the page. */
  onLeave?: () => void;
}

/** A tool's key, as its button says it: to the eye ("Ctrl+F") and to a screen reader. */
const written = ({ key, ctrl, shift }: ToolKey) => [...(ctrl ? ["ctrl"] : []), ...(shift ? ["shift"] : []), key];
const said = ({ key, ctrl, shift }: ToolKey) => [...(ctrl ? [onMac() ? "Meta" : "Control"] : []), ...(shift ? ["Shift"] : []), key].join("+");

/** The bar over the page: the tools' buttons on its two sides, the book's title between them. */
export function Bar({ reader, tools, onUse, canBack, wide, onWide, full, onFull, onLeave }: Props) {
  const { t } = useTranslation();
  const { book } = reader;
  // (in a low window its buttons are one row, which scrolls)
  const bar = useRef<HTMLDivElement>(null);
  useMoreAcross(bar);
  const buttons = (side: ReaderTool["button"]) =>
    tools
      .filter((tool) => tool.button === side)
      .map((tool) => (
        <button
          key={tool.name}
          type="button"
          className="secondary"
          aria-pressed={tool.panel ? reader.panel === tool.name : tool.on?.(reader)}
          aria-keyshortcuts={tool.key ? said(tool.key) : undefined}
          title={tool.key ? `${t(tool.label)} (${chord(t, ...written(tool.key))})` : undefined}
          onClick={(e) => onUse(tool, e.currentTarget)}
          disabled={!reader.ready && !tool.early}
        >
          {t(tool.label)}
        </button>
      ));
  return (
    <div className="reading-bar" ref={bar}>
      <div className="reading-tools">
        {onLeave ? (
          <button type="button" className="secondary reading-leave" onClick={onLeave}>
            <span className="reading-leave-arrow" aria-hidden="true">
              ‹
            </span>{" "}
            {t("nav.library")}
          </button>
        ) : null}
        {buttons("start")}
        {canBack ? (
          // (an arrow alone where the bar has little room: its words are the longest there are)
          <button type="button" className="secondary reading-back" title={t("reading.back")} onClick={() => reader.view?.history.back()}>
            <span className="reading-back-arrow" aria-hidden="true">
              ←
            </span>
            <span className="reading-back-words">{t("reading.back")}</span>
          </button>
        ) : null}
      </div>
      <p className="reading-title" role="heading" aria-level={1}>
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
        {buttons("end")}
        {full || onLeave ? null : (
          <button type="button" className="secondary" aria-pressed={wide} onClick={() => onWide(!wide)}>
            {wide ? t("reading.showMenu") : t("reading.hideMenu")}
          </button>
        )}
        {onLeave ? null : (
          <button type="button" className="secondary" aria-pressed={full} aria-keyshortcuts="F11" title={onMac() ? undefined : `${t("reading.fullScreen")} (F11)`} onClick={onFull}>
            {t("reading.fullScreen")}
          </button>
        )}
      </div>
    </div>
  );
}
