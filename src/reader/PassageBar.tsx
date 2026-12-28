import { useLayoutEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Passage, Reader } from "./reader";
import type { ReaderTool } from "./tools";

/** The space between the bar and the passage, and between the bar and the edges of the stage. */
const GAP = 8;

/** The small bar beside a passage selected: what the tools offer to do with it. */
export function PassageBar({ passage, reader, tools, onDone }: { passage: Passage; reader: Reader; tools: readonly ReaderTool[]; onDone: () => void }) {
  const { t } = useTranslation();
  const bar = useRef<HTMLDivElement>(null);
  // over the passage; under it when there is no room; on it when it fills the page
  useLayoutEffect(() => {
    const element = bar.current;
    const stage = element?.parentElement;
    if (!element || !stage) return;
    const { box } = passage;
    const left = (box.left + box.right - element.offsetWidth) / 2;
    const [over, under] = [box.top - GAP - element.offsetHeight, box.bottom + GAP];
    const top = over >= GAP ? over : under + element.offsetHeight + GAP <= stage.clientHeight ? under : GAP;
    element.style.left = `${Math.max(GAP, Math.min(left, stage.clientWidth - element.offsetWidth - GAP))}px`;
    element.style.top = `${top}px`;
  });
  return (
    <div className="reading-passage" role="toolbar" aria-label={passage.text.slice(0, 80)} ref={bar}>
      {tools.flatMap((tool) =>
        (tool.passage ?? []).map(({ name, label, className, does }) => (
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
    </div>
  );
}
