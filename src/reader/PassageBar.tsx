import { useLayoutEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { putBeside } from "./beside";
import type { Passage, Reader } from "./reader";
import type { ReaderTool } from "./tools";

/** What a tool offers for this passage of the book; for one or another when none is given. */
export const offeredFor = (tool: ReaderTool, reader: Reader, passage?: Passage) => (tool.passage ?? []).filter(({ offered }) => offered?.(reader, passage) ?? true);

/** The small bar beside a passage selected: what the tools offer to do with it. */
export function PassageBar({ passage, reader, tools, onDone }: { passage: Passage; reader: Reader; tools: readonly ReaderTool[]; onDone: () => void }) {
  const { t } = useTranslation();
  const bar = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => putBeside(bar.current, passage.box));
  const said = tools.map((tool) => tool.passageSaid?.(reader)).filter((key): key is string => !!key);
  const offered = tools.map((tool) => ({ tool, actions: offeredFor(tool, reader, passage) }));
  // (a long passage, when the only thing offered is for a word)
  if (!offered.some(({ actions }) => actions.length)) return null;
  return (
    <div className="reading-passage" role="toolbar" aria-label={passage.text.slice(0, 80)} ref={bar}>
      {offered.flatMap(({ tool, actions }) =>
        actions.map(({ name, label, className, does }) => (
          <button
            key={`${tool.name}.${name}`}
            type="button"
            className={className ?? "secondary"}
            aria-label={className ? t(label) : undefined}
            title={className ? t(label) : undefined}
            onClick={() => {
              does(reader, passage);
              onDone();
            }}
          >
            {className ? null : t(label)}
          </button>
        )),
      )}
      {said.map((key) => (
        <p key={key} className="muted small">
          {t(key)}
        </p>
      ))}
    </div>
  );
}
