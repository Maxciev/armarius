import type { RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Reader } from "./reader";
import type { ReaderTool } from "./tools";

/**
 * The panel of a tool, over the page. It is there, and takes the focus, before what it holds is
 * read; a click beside it closes it, as Escape does (`useKeys.ts`).
 */
export function Panel({ tool, reader, boxRef }: { tool: ReaderTool; reader: Reader; boxRef: RefObject<HTMLElement | null> }) {
  const { t } = useTranslation();
  if (!tool.panel) return null;
  const { body: Body, className, nav, beside } = tool.panel;
  const Box = nav ? "nav" : "div";
  return (
    <>
      {beside ? null : (
        // eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- the shade under a panel: a click there closes it, Escape does from the keyboard
        <div className="reading-shade" onClick={() => reader.open(null)} />
      )}
      <Box
        key={tool.name}
        className={`reading-panel ${className}`}
        role={nav ? undefined : "group"}
        aria-label={t(tool.label)}
        tabIndex={-1}
        ref={(element: HTMLElement | null) => void (boxRef.current = element)}
      >
        <Body reader={reader} />
      </Box>
    </>
  );
}
