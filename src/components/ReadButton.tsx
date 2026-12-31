// "Read" on a book's page, "Continue (41 %)" once begun: on one line in every language, however
// narrow the window. Where the whole does not fit, the part read goes (it is in
// the button's title), then "Read" stands for "Continue"; the button keeps its height, so the title under it its place.

import { useLayoutEffect, useRef, useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";

/** The words of the button, the fullest first. */
function wordsFor(t: TFunction, percent: string | null): string[] {
  if (percent === null) return [t("reading.read")];
  // ("Continue ()": the brackets, those of Chinese and Japanese too, go with what they held)
  const bare = t("reading.resume", { percent: "" }).replace(/\s*[(（]\s*[)）]/, "");
  return [t("reading.resume", { percent }), bare, t("reading.read")];
}

export function ReadButton({ percent, disabled, onRead }: { percent: string | null; disabled: boolean; onRead: () => void }) {
  const { t } = useTranslation();
  const said = useRef<HTMLSpanElement>(null);
  const words = wordsFor(t, percent);
  const all = words.join("\n");
  // how many of the fullest were too long, for these words in this width
  const [short, setShort] = useState({ all, by: 0 });
  const by = short.all === all ? short.by : 0;
  useLayoutEffect(() => {
    const line = said.current;
    if (line && line.scrollWidth > line.clientWidth && by < all.split("\n").length - 1) setShort({ all, by: by + 1 });
  }, [all, by, short]);
  // (another width: the fullest is tried again)
  useLayoutEffect(() => {
    const button = said.current?.parentElement;
    if (!button) return;
    let width = button.offsetWidth;
    const sizes = new ResizeObserver(() => {
      if (button.offsetWidth === width) return;
      width = button.offsetWidth;
      setShort({ all, by: 0 });
    });
    sizes.observe(button);
    return () => sizes.disconnect();
  }, [all]);
  return (
    <button type="button" className="primary" onClick={onRead} disabled={disabled} title={by ? words[0] : undefined}>
      <span ref={said}>{words[by]}</span>
    </button>
  );
}
